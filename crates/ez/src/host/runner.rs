//! One session at work: it takes one action after another, and hears the user while a turn runs.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use ez_core::{CheckpointStore, CompactEnd, Session};
use ez_protocol::Event;
use ez_skills::Skill;
use ez_tools::Environment;
use ez_tools::project_files::project_files;
use ez_tui::{SessionAction, UiUpdate};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::branch::branch;
use crate::changes_view::file_diffs;
use crate::host::live::Live;
use crate::host::{SharedCatalog, lock};
use crate::providers::{Configured, Connected, NoKey, connect};
use crate::rewind_view::rewind_points;
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::skills_for;

pub(super) struct Runner {
    session: Session,
    configured: Configured,
    catalog: SharedCatalog,
    tools: BuiltinTools,
    env: Environment,
    live: Arc<Live>,
    /// Whether the queue waits because the last message of it could not be sent.
    held: bool,
    /// Actions that came during a turn and have to wait for its end.
    later: VecDeque<SessionAction>,
}

/// What keeps a session busy.
enum Work {
    Prompt(String),
    Again,
    Compact,
}

impl Runner {
    pub(super) fn new(
        session: Session,
        configured: Configured,
        catalog: SharedCatalog,
        live: Arc<Live>,
        env: Environment,
    ) -> Self {
        Self {
            tools: BuiltinTools::new(skills_for(&session.cwd), env.clone()),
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
    pub(super) async fn run(mut self, mut actions: mpsc::UnboundedReceiver<SessionAction>) {
        let skills = skill_rows(self.tools.skills());
        self.live.send(&UiUpdate::Skills(Some(self.session.id.clone()), skills));
        let mut worked = false;
        loop {
            // A turn can change the branch, and so can the user between turns.
            let branch = branch(&self.session.cwd);
            self.live.send(&UiUpdate::Branch(self.session.id.clone(), branch));
            if actions.is_closed() && actions.is_empty() {
                // The host has what is left of the queue. Whatever else was put off is still done.
                self.held = true;
                self.later.retain(|action| !is_work(action));
            }
            let action = match self.next() {
                Some(action) => action,
                None => {
                    self.live.rest(&actions, std::mem::take(&mut worked));
                    match actions.recv().await {
                        Some(action) => action,
                        None => return,
                    }
                }
            };
            worked |= is_work(&action);
            self.take(action, &mut actions).await;
        }
    }

    /// What was put off comes first, then the queue.
    fn next(&mut self) -> Option<SessionAction> {
        self.later.pop_front().or_else(|| {
            let text = (!self.held).then(|| self.live.next_queued()).flatten()?;
            Some(SessionAction::from_message(text))
        })
    }

    async fn take(&mut self, action: SessionAction, actions: &mut mpsc::UnboundedReceiver<SessionAction>) {
        match action {
            // Steering without a turn to steer is just a message.
            SessionAction::Prompt(text) | SessionAction::Steer(text) | SessionAction::SteerNow(text) => {
                self.work(Work::Prompt(text), actions).await;
            }
            SessionAction::Queue(text) => self.live.enqueue(text),
            SessionAction::Unqueue(text) => self.live.unqueue(&text),
            SessionAction::Run(command) => self.run_own(&command, actions).await,
            SessionAction::ListFiles => self.files().send_files(),
            SessionAction::Retry => self.work(Work::Again, actions).await,
            SessionAction::Compact => self.work(Work::Compact, actions).await,
            SessionAction::SetMode(mode) => self.session.controls().set_mode(mode),
            SessionAction::SetSandbox(on) => self.session.controls().set_sandbox(on),
            SessionAction::SetEffort(effort) => self.session.controls().set_effort(effort),
            SessionAction::SwitchModel(model) => self.session.switch_model(model),
            SessionAction::ListChanges => self.files().send_changes(),
            SessionAction::ListRewind => {
                let points = rewind_points(&self.session);
                self.live.send(&UiUpdate::RewindPoints(self.session.id.clone(), points));
            }
            SessionAction::RewindTo(turn) => {
                self.session.rewind(turn);
            }
            SessionAction::StopAll => self.live.clear_queue(),
            // The turn they were meant for has ended.
            SessionAction::Approve(..) | SessionAction::Cancel => {}
        }
    }

    async fn work(&mut self, work: Work, actions: &mut mpsc::UnboundedReceiver<SessionAction>) {
        let provider = self.connect();
        self.held = provider.is_none();
        let Some(provider) = provider else {
            if let Work::Prompt(text) = work {
                self.live.give_back(text);
            }
            return;
        };
        let cancel = CancellationToken::new();
        let controls = self.session.controls();
        let files = self.files();
        let live = Arc::clone(&self.live);
        let turn = do_work(&mut self.session, work, &provider, &self.tools, &live, cancel.clone());
        let mut turn = Box::pin(turn);
        let mut open = true;
        let note = loop {
            tokio::select! {
                note = &mut turn => break note,
                action = actions.recv(), if open => match action {
                    Some(SessionAction::Cancel) => cancel.cancel(),
                    Some(SessionAction::StopAll) => {
                        cancel.cancel();
                        stop_waiting(&mut self.later, &live);
                    }
                    Some(SessionAction::Approve(number, reply)) => live.answer(number, reply),
                    // Sent from a window that did not know yet that a turn runs.
                    Some(SessionAction::Prompt(text) | SessionAction::Queue(text)) => live.enqueue(text),
                    Some(SessionAction::Unqueue(text)) => live.unqueue(&text),
                    // Asked while a turn runs, this shows the changes as they are made.
                    Some(SessionAction::ListChanges) => files.send_changes(),
                    Some(SessionAction::ListFiles) => files.send_files(),
                    Some(SessionAction::Steer(text)) => controls.steer(text),
                    Some(SessionAction::SteerNow(text)) => controls.steer_now(text),
                    Some(SessionAction::SetSandbox(on)) => controls.set_sandbox(on),
                    Some(SessionAction::SetEffort(effort)) => controls.set_effort(effort),
                    Some(SessionAction::SetMode(mode)) => {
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
        let late = controls.take_notes();
        if !late.is_empty() {
            self.later.push_front(SessionAction::Prompt(late.join("\n\n")));
        }
        let unsaved = self.session.take_save_error();
        let unsaved = unsaved.map(|error| format!("this session is no longer saved: {error}"));
        for note in note.into_iter().chain(unsaved) {
            self.live.send(&UiUpdate::Notice(self.session.id.clone(), note));
        }
    }

    /// Runs the user's own command. It needs no provider, and can be stopped like a turn.
    async fn run_own(&mut self, command: &str, actions: &mut mpsc::UnboundedReceiver<SessionAction>) {
        let cancel = CancellationToken::new();
        let files = self.files();
        let mut run = Box::pin(self.session.run_command(command, &self.tools, cancel.clone()));
        let mut open = true;
        loop {
            tokio::select! {
                () = &mut run => break,
                action = actions.recv(), if open => match action {
                    Some(SessionAction::Cancel) => cancel.cancel(),
                    Some(SessionAction::StopAll) => {
                        cancel.cancel();
                        stop_waiting(&mut self.later, &self.live);
                    }
                    Some(SessionAction::ListChanges) => files.send_changes(),
                    Some(SessionAction::ListFiles) => files.send_files(),
                    Some(SessionAction::Prompt(text) | SessionAction::Queue(text)) => self.live.enqueue(text),
                    Some(SessionAction::Unqueue(text)) => self.live.unqueue(&text),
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

    fn connect(&self) -> Option<Connected> {
        let connected = connect(&self.session.model, &self.configured, &lock(&self.catalog), &self.env);
        match connected {
            Ok(connected) => Some(connected),
            Err(error) => {
                let (session_id, message) = (self.session.id.clone(), error.to_string());
                match error.downcast::<NoKey>() {
                    Ok(NoKey { provider }) => self.live.send_one(UiUpdate::NoKey {
                        session_id,
                        provider,
                        message,
                    }),
                    Err(_) => self.live.send(&UiUpdate::Event(Event::SessionError {
                        session_id,
                        message,
                        retryable: false,
                    })),
                }
                None
            }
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
    )
}

/// Forgets the work that waits for the end of what runs now.
fn stop_waiting(later: &mut VecDeque<SessionAction>, live: &Live) {
    later.retain(|action| !is_work(action));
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

    fn send_changes(&self) {
        let files = file_diffs(&self.checkpoints, &self.cwd);
        self.live.send(&UiUpdate::Changes(self.id.clone(), files));
    }
}

/// Does the work, and returns what the user should know about it that no event says.
async fn do_work(
    session: &mut Session,
    work: Work,
    provider: &Connected,
    tools: &BuiltinTools,
    live: &Live,
    cancel: CancellationToken,
) -> Option<String> {
    match work {
        Work::Prompt(text) => {
            match named_skill(&text, tools.skills()) {
                Some(input) => {
                    session
                        .call_for_user(&text, "skill", input, tools, cancel.clone())
                        .await;
                    session.continue_turn(provider, tools, live, cancel).await;
                }
                None => {
                    session.run_turn(&text, provider, tools, live, cancel).await;
                }
            }
            None
        }
        Work::Again => {
            session.continue_turn(provider, tools, live, cancel).await;
            None
        }
        Work::Compact => match session.compact(provider, tools, cancel).await {
            CompactEnd::Done => None,
            CompactEnd::Nothing => Some("there is nothing to sum up yet".to_owned()),
            CompactEnd::Stopped => Some("stopped; the conversation is as it was".to_owned()),
            CompactEnd::Failed(message) => Some(format!("could not sum up: {message}")),
        },
    }
}

/// The call a message such as `/release 1.2` stands for, when there is a skill of that name.
fn named_skill(text: &str, skills: &[Skill]) -> Option<Value> {
    let rest = text.strip_prefix('/')?;
    let (name, arguments) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let skill = skills.iter().find(|skill| skill.name == name)?;
    Some(json!({ "name": skill.name, "arguments": arguments.trim() }))
}

/// Skills as the list over the prompt shows them.
pub(super) fn skill_rows(skills: &[Skill]) -> Vec<(String, String)> {
    let rows = skills
        .iter()
        .map(|skill| (format!("/{}", skill.name), skill.description.clone()));
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::named_skill;
    use ez_skills::Skill;
    use serde_json::json;

    #[test]
    fn a_message_that_starts_with_a_skill_opens_it() {
        let skills = [Skill {
            name: "release".to_owned(),
            description: "Ship.".to_owned(),
            folder: "/s/release".into(),
            user_only: false,
        }];
        let opened = Some(json!({ "name": "release", "arguments": "1.2 now" }));
        assert_eq!(named_skill("/release 1.2 now", &skills), opened);
        let bare = Some(json!({ "name": "release", "arguments": "" }));
        assert_eq!(named_skill("/release", &skills), bare);
        for text in ["release", "/releases", "/usr/bin/release", "see /release"] {
            assert_eq!(named_skill(text, &skills), None, "{text}");
        }
    }
}
