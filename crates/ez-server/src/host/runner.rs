//! One session at work: it takes one action after another, and hears the user while a turn runs.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use ez_core::{CheckpointStore, Session};
use ez_protocol::{Config, Environment, ErrorCause, Event, SessionAction, UiUpdate};
use ez_skills::Skill;
use ez_tools::commits::commits;
use ez_tools::project_files::project_files;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::branch::branch;
use crate::changes_view::file_diffs;
use crate::code_checks::language_servers;
use crate::error::ConnectError;
use crate::hooks::SessionHooks;
use crate::host::catalog::SharedCatalog;
use crate::host::live::Live;
use crate::host::work::{Means, Work, begin};
use crate::host::{SharedConfigured, Told};
use crate::mcp::McpServers;
use crate::model_routes::AnyModel;
use crate::rewind_view::rewind_points;
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::skills_for;

pub(super) struct Runner {
    session: Session,
    configured: SharedConfigured,
    catalog: SharedCatalog,
    tools: BuiltinTools,
    mcp: McpServers,
    hooks: SessionHooks,
    env: Environment,
    live: Arc<Live>,
    /// Whether the queue waits because the last message of it could not be sent.
    held: bool,
    /// Actions that came during a turn and have to wait for its end.
    later: VecDeque<Told>,
}

impl Runner {
    pub(super) fn new(
        mut session: Session,
        cfg: &Config,
        configured: SharedConfigured,
        catalog: SharedCatalog,
        live: Arc<Live>,
        env: Environment,
    ) -> Self {
        let (id, windows) = (session.id.clone(), Arc::clone(&live));
        let tell = move |line| windows.send(&UiUpdate::Notice(id.clone(), line));
        session.set_code_checks(language_servers(cfg, &session, env.clone(), tell));
        let others = AnyModel {
            configured: Arc::clone(&configured),
            catalog: Arc::clone(&catalog),
            env: env.clone(),
        };
        session.set_routes(cfg.models.clone(), Arc::new(others));
        Self {
            tools: BuiltinTools::new(skills_for(&session.cwd), env.clone()).with_search(cfg.web_search.clone()),
            mcp: McpServers::new(cfg, &session.cwd, env.clone()),
            hooks: SessionHooks::new(cfg, &session.cwd, env.clone()),
            session,
            configured,
            catalog,
            env,
            live,
            held: false,
            later: VecDeque::new(),
        }
    }

    /// Works until nobody holds the session any more.
    pub(super) async fn run(mut self, mut actions: mpsc::UnboundedReceiver<Told>) {
        let skills = skill_rows(self.tools.skills());
        self.live.send(&UiUpdate::Skills(Some(self.session.id.clone()), skills));
        let mut worked = false;
        loop {
            // A turn can change the branch, and so can the user between turns.
            self.live.on_branch(branch(&self.session.cwd));
            if actions.is_closed() && actions.is_empty() {
                // The host has what is left of the queue. Whatever else was put off is still done.
                self.held = true;
                self.later.retain(|told| !is_work(&told.action));
            }
            let told = match self.next() {
                Some(told) => told,
                None => {
                    self.live.rest(&actions, std::mem::take(&mut worked));
                    match actions.recv().await {
                        Some(told) => told,
                        None => return,
                    }
                }
            };
            worked |= is_work(&told.action);
            self.take(told, &mut actions).await;
        }
    }

    /// What was put off comes first, then the queue.
    fn next(&mut self) -> Option<Told> {
        if let Some(told) = self.later.pop_front() {
            return Some(told);
        }
        if self.held {
            return None;
        }
        let (window, text) = self.live.next_queued()?;
        Some(Told {
            window,
            action: SessionAction::from_message(text),
        })
    }

    async fn take(&mut self, told: Told, actions: &mut mpsc::UnboundedReceiver<Told>) {
        let Told { window, action } = told;
        match action {
            // Steering without a turn to steer is just a message.
            SessionAction::Prompt(text) | SessionAction::Steer(text) | SessionAction::SteerNow(text) => {
                self.work(Work::Prompt { text, from: window }, actions).await;
            }
            SessionAction::Queue(text) => self.live.enqueue(window, text),
            SessionAction::Unqueue(text) => self.live.unqueue(&text),
            SessionAction::Run(command) => self.run_own(&command, actions).await,
            SessionAction::ListFiles => self.files().send_files(),
            SessionAction::ListCommits => self.files().send_commits(),
            SessionAction::Retry => self.work(Work::Again { from: window }, actions).await,
            SessionAction::Compact => self.work(Work::Compact { from: window }, actions).await,
            SessionAction::BuildPlan(id) => self.work(Work::BuildPlan { id, from: window }, actions).await,
            SessionAction::EditPlan(id, plan) => self.session.edit_plan(&id, plan),
            SessionAction::PutPlanAway(id) => self.session.put_plan_away(&id),
            SessionAction::ShowPlan(id) => self.session.show_plan(&id),
            SessionAction::SetMode(mode) => self.session.controls().set_mode(mode),
            SessionAction::SetSandbox(on) => self.session.controls().set_sandbox(on),
            SessionAction::SetEffort(effort) => self.session.controls().set_effort(effort),
            SessionAction::SwitchModel(model) => self.session.switch_model(model),
            SessionAction::ListChanges => self.files().send_changes(),
            SessionAction::ListRewind => {
                let (id, cwd, checkpoints, live) = (
                    self.session.id.clone(),
                    self.session.cwd.clone(),
                    self.session.checkpoints.clone(),
                    Arc::clone(&self.live),
                );
                let _ = tokio::task::spawn_blocking(move || {
                    let points = rewind_points(&checkpoints, &cwd);
                    live.send(&UiUpdate::RewindPoints(id, points));
                })
                .await;
            }
            SessionAction::RewindTo(turn) => {
                self.session.rewind(turn).await;
            }
            SessionAction::StopAll => self.live.clear_queue(),
            // The turn they were meant for has ended.
            SessionAction::Approve(..) | SessionAction::Cancel | SessionAction::TryNow => {}
        }
    }

    async fn work(&mut self, work: Work, actions: &mut mpsc::UnboundedReceiver<Told>) {
        let cancel = CancellationToken::new();
        let controls = self.session.controls();
        let files = self.files();
        let live = Arc::clone(&self.live);
        let configured = self.configured.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let means = Means {
            configured: &configured,
            catalog: &self.catalog,
            tools: &self.tools,
            mcp: &self.mcp,
            hooks: &self.hooks,
            env: &self.env,
            live: &self.live,
        };
        let turn = begin(&mut self.session, work, &means, cancel.clone());
        let mut turn = Box::pin(turn);
        let mut open = true;
        // The window that sent the last note, for the ones the turn does not read any more.
        let mut steered = None;
        let end = loop {
            tokio::select! {
                end = &mut turn => break end,
                told = actions.recv(), if open => match told {
                    Some(Told {
                        action: SessionAction::Cancel,
                        ..
                    }) => cancel.cancel(),
                    Some(Told { action: SessionAction::StopAll, .. }) => {
                        cancel.cancel();
                        stop_waiting(&mut self.later, &live);
                    }
                    Some(Told { action: SessionAction::Approve(number, reply), .. }) => {
                        live.answer(number, reply);
                    }
                    // Sent from a window that did not know yet that a turn runs.
                    Some(Told { window, action: SessionAction::Prompt(text) | SessionAction::Queue(text) }) => {
                        live.enqueue(window, text);
                    }
                    Some(Told { action: SessionAction::Unqueue(text), .. }) => live.unqueue(&text),
                    // Asked while a turn runs, this shows the changes as they are made.
                    Some(Told { action: SessionAction::ListChanges, .. }) => files.send_changes(),
                    Some(Told { action: SessionAction::ListFiles, .. }) => files.send_files(),
                    Some(Told { action: SessionAction::ListCommits, .. }) => files.send_commits(),
                    Some(Told { window, action: SessionAction::Steer(text) }) => {
                        steered = window;
                        controls.steer(text);
                    }
                    Some(Told { window, action: SessionAction::SteerNow(text) }) => {
                        steered = window;
                        controls.steer_now(text);
                    }
                    Some(Told { action: SessionAction::TryNow, .. }) => controls.try_now(),
                    Some(Told { action: SessionAction::SetSandbox(on), .. }) => controls.set_sandbox(on),
                    Some(Told { action: SessionAction::SetEffort(effort), .. }) => controls.set_effort(effort),
                    Some(Told { action: SessionAction::SetMode(mode), .. }) => {
                        controls.set_mode(mode);
                        live.recheck();
                    }
                    Some(later) => self.later.push_back(later),
                    None => {
                        open = false;
                        cancel.cancel();
                    }
                },
            }
        };
        drop(turn);
        self.held = end.is_err();
        let note = end.unwrap_or_else(|(work, why)| {
            self.not_begun(work, why);
            None
        });
        let late = controls.take_notes();
        if !late.is_empty() {
            self.later.push_front(Told {
                window: steered,
                action: SessionAction::Prompt(late.join("\n\n")),
            });
        }
        let unsaved = self.session.take_save_error();
        let unsaved = unsaved.map(|error| format!("this session is no longer saved: {error}"));
        for note in note.into_iter().chain(unsaved) {
            self.live.send(&UiUpdate::Notice(self.session.id.clone(), note));
        }
    }

    /// Runs the user's own command. It needs no provider, and can be stopped like a turn.
    async fn run_own(&mut self, command: &str, actions: &mut mpsc::UnboundedReceiver<Told>) {
        let cancel = CancellationToken::new();
        let files = self.files();
        let mut run = Box::pin(self.session.run_command(command, &self.tools, cancel.clone()));
        let mut open = true;
        loop {
            tokio::select! {
                () = &mut run => break,
                told = actions.recv(), if open => match told {
                    Some(Told { action: SessionAction::Cancel, .. }) => cancel.cancel(),
                    Some(Told { action: SessionAction::StopAll, .. }) => {
                        cancel.cancel();
                        stop_waiting(&mut self.later, &self.live);
                    }
                    Some(Told { action: SessionAction::ListChanges, .. }) => files.send_changes(),
                    Some(Told { action: SessionAction::ListFiles, .. }) => files.send_files(),
                    Some(Told { action: SessionAction::ListCommits, .. }) => files.send_commits(),
                    Some(Told { window, action: SessionAction::Prompt(text) | SessionAction::Queue(text) }) => {
                        self.live.enqueue(window, text);
                    }
                    Some(Told { action: SessionAction::Unqueue(text), .. }) => self.live.unqueue(&text),
                    Some(later) => self.later.push_back(later),
                    None => {
                        open = false;
                        cancel.cancel();
                    }
                },
            }
        }
    }

    fn files(&self) -> Files {
        Files {
            id: self.session.id.clone(),
            cwd: self.session.cwd.clone(),
            checkpoints: self.session.checkpoints.clone(),
            live: Arc::clone(&self.live),
        }
    }

    /// Gives the message back that could not be sent, and says why unless the user stopped it.
    fn not_begun(&self, work: Work, why: Option<ConnectError>) {
        let (text, from) = match work {
            Work::Prompt { text, from } => (Some(text), from),
            Work::Again { from } | Work::Compact { from } | Work::BuildPlan { from, .. } => (None, from),
        };
        if let Some(text) = text {
            self.live.give_back(from, text);
        }
        let Some(why) = why else {
            return;
        };
        let (session_id, message) = (self.session.id.clone(), why.to_string());
        match why {
            ConnectError::NoAddress { provider } | ConnectError::NoKey { provider, .. } => self.live.send_one(
                from,
                UiUpdate::NoKey {
                    session_id,
                    provider,
                    message,
                },
            ),
            ConnectError::NoModel
            | ConnectError::BadAddress { .. }
            | ConnectError::PlainHttp { .. }
            | ConnectError::NoClient => self.live.send(&UiUpdate::Event(Event::SessionError {
                session_id,
                message,
                retryable: false,
                retry_after_ms: None,
                cause: ErrorCause::Other,
            })),
        }
    }
}

/// Whether an action keeps a session busy, and is not just a change to how it works.
const fn is_work(action: &SessionAction) -> bool {
    matches!(
        action,
        SessionAction::Prompt(_)
            | SessionAction::Steer(_)
            | SessionAction::SteerNow(_)
            | SessionAction::Run(_)
            | SessionAction::Retry
            | SessionAction::Compact
            | SessionAction::BuildPlan(_)
    )
}

/// Forgets the work that waits for the end of what runs now.
fn stop_waiting(later: &mut VecDeque<Told>, live: &Live) {
    later.retain(|told| !is_work(&told.action));
    live.clear_queue();
}

/// Tells the screen about the project's files, also while a turn holds the session.
struct Files {
    id: String,
    cwd: PathBuf,
    checkpoints: CheckpointStore,
    live: Arc<Live>,
}

impl Files {
    /// Lists the project's files, which can take a moment in a large one.
    fn send_files(&self) {
        let (id, cwd, live) = (self.id.clone(), self.cwd.clone(), Arc::clone(&self.live));
        tokio::task::spawn_blocking(move || {
            live.send(&UiUpdate::ProjectFiles(id, project_files(&cwd)));
        });
    }

    fn send_commits(&self) {
        let (id, cwd, live) = (self.id.clone(), self.cwd.clone(), Arc::clone(&self.live));
        tokio::task::spawn_blocking(move || live.send(&UiUpdate::Commits(id, commits(&cwd))));
    }

    fn send_changes(&self) {
        let (id, cwd, checkpoints, live) = (
            self.id.clone(),
            self.cwd.clone(),
            self.checkpoints.clone(),
            Arc::clone(&self.live),
        );
        tokio::task::spawn_blocking(move || {
            // Read and sent in one go, so an older look at the files never replaces a newer one.
            let _sending = live.sending_changes.lock().unwrap_or_else(PoisonError::into_inner);
            let files = file_diffs(&checkpoints, &cwd);
            live.send(&UiUpdate::Changes(id, files));
        });
    }
}

/// Skills as the list over the prompt shows them.
pub(super) fn skill_rows(skills: &[Skill]) -> Vec<(String, String)> {
    let rows = skills
        .iter()
        .map(|skill| (format!("/{}", skill.name), skill.description.clone()));
    rows.collect()
}
