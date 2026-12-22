//! One session at work: it takes one action after another, and hears the user while a turn runs.

use std::collections::VecDeque;
use std::path::PathBuf;

use ez_core::{ApprovalReply, CheckpointStore, CompactEnd, Session, SessionStore};
use ez_protocol::Event;
use ez_skills::Skill;
use ez_tools::project_files::project_files;
use ez_tui::{SessionAction, UiUpdate};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::branch::branch;
use crate::changes_view::file_diffs;
use crate::host::answers::Answers;
use crate::host::{SharedCatalog, list_sessions, lock};
use crate::providers::{Connected, connect};
use crate::rewind_view::rewind_points;
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::skills_for;

/// Where a provider answers, when the config says so.
#[derive(Debug, Clone)]
pub(super) struct Address {
    pub(super) provider: String,
    pub(super) base_url: Option<String>,
}

pub(super) struct Runner {
    session: Session,
    address: Address,
    catalog: SharedCatalog,
    tools: BuiltinTools,
    answers: Answers,
    updates: mpsc::UnboundedSender<UiUpdate>,
    store: Option<SessionStore>,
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
        address: Address,
        catalog: SharedCatalog,
        updates: mpsc::UnboundedSender<UiUpdate>,
        store: Option<SessionStore>,
    ) -> Self {
        Self {
            answers: Answers::new(session.id.clone(), updates.clone()),
            tools: BuiltinTools::with_skills(skills_for(&session.cwd)),
            session,
            address,
            catalog,
            updates,
            store,
            later: VecDeque::new(),
        }
    }

    /// Works until the tab is closed.
    pub(super) async fn run(mut self, mut actions: mpsc::UnboundedReceiver<SessionAction>) {
        let skills = skill_rows(self.tools.skills());
        let _ = self
            .updates
            .send(UiUpdate::Skills(Some(self.session.id.clone()), skills));
        loop {
            // A turn can change the branch, and so can the user between turns.
            let branch = branch(&self.session.cwd);
            let _ = self.updates.send(UiUpdate::Branch(self.session.id.clone(), branch));
            let action = match self.later.pop_front() {
                Some(action) => action,
                None => match actions.recv().await {
                    Some(action) => action,
                    None => return,
                },
            };
            match action {
                // Steering without a turn to steer is just a message.
                SessionAction::Prompt(text) | SessionAction::Steer(text) | SessionAction::SteerNow(text) => {
                    self.work(Work::Prompt(text), &mut actions).await;
                }
                SessionAction::Run(command) => self.run_own(&command, &mut actions).await,
                SessionAction::ListFiles => self.files().send_files(),
                SessionAction::Retry => self.work(Work::Again, &mut actions).await,
                SessionAction::Compact => self.work(Work::Compact, &mut actions).await,
                SessionAction::SetMode(mode) => self.session.controls().set_mode(mode),
                SessionAction::SetSandbox(on) => self.session.controls().set_sandbox(on),
                SessionAction::SetEffort(effort) => self.session.controls().set_effort(effort),
                SessionAction::SwitchModel(model) => self.session.switch_model(model),
                SessionAction::ListChanges => self.files().send_changes(),
                SessionAction::ListRewind => {
                    let points = rewind_points(&self.session);
                    let _ = self
                        .updates
                        .send(UiUpdate::RewindPoints(self.session.id.clone(), points));
                }
                SessionAction::RewindTo(turn) => {
                    self.session.rewind(turn);
                }
                // The turn they were meant for has ended.
                SessionAction::Approve(_) | SessionAction::Cancel => {}
            }
        }
    }

    async fn work(&mut self, work: Work, actions: &mut mpsc::UnboundedReceiver<SessionAction>) {
        let Some(provider) = self.connect() else {
            if let Work::Prompt(text) = work {
                let _ = self.updates.send(UiUpdate::GiveBack(self.session.id.clone(), text));
            }
            return;
        };
        let cancel = CancellationToken::new();
        let controls = self.session.controls();
        let files = self.files();
        let answers = &self.answers;
        let turn = do_work(&mut self.session, work, &provider, &self.tools, answers, cancel.clone());
        let mut turn = Box::pin(turn);
        let mut open = true;
        let note = loop {
            tokio::select! {
                note = &mut turn => break note,
                action = actions.recv(), if open => match action {
                    Some(SessionAction::Cancel) => cancel.cancel(),
                    Some(SessionAction::Approve(reply)) => answers.give(reply),
                    // Asked while a turn runs, this shows the changes as they are made.
                    Some(SessionAction::ListChanges) => files.send_changes(),
                    Some(SessionAction::ListFiles) => files.send_files(),
                    Some(SessionAction::Steer(text)) => controls.steer(text),
                    Some(SessionAction::SteerNow(text)) => controls.steer_now(text),
                    Some(SessionAction::SetSandbox(on)) => controls.set_sandbox(on),
                    Some(SessionAction::SetEffort(effort)) => controls.set_effort(effort),
                    Some(SessionAction::SetMode(mode)) => {
                        controls.set_mode(mode);
                        // An open question may be none in the new mode.
                        answers.give(ApprovalReply::Recheck);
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
            let _ = self.updates.send(UiUpdate::Notice(self.session.id.clone(), note));
        }
        if let Some(store) = &self.store {
            list_sessions(store.clone(), self.updates.clone());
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
                    Some(SessionAction::ListChanges) => files.send_changes(),
                    Some(SessionAction::ListFiles) => files.send_files(),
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
            updates: self.updates.clone(),
        }
    }

    fn connect(&self) -> Option<Connected> {
        let provider = &self.session.model.provider;
        let base_url = self
            .address
            .base_url
            .as_deref()
            .filter(|_| *provider == self.address.provider);
        let connected = connect(&self.session.model, base_url, &lock(&self.catalog));
        match connected {
            Ok(connected) => Some(connected),
            Err(error) => {
                let _ = self.updates.send(UiUpdate::Event(Event::SessionError {
                    session_id: self.session.id.clone(),
                    message: error.to_string(),
                    retryable: false,
                }));
                None
            }
        }
    }
}

/// Tells the screen about the project's files, also while a turn holds the session.
struct Files {
    id: String,
    cwd: PathBuf,
    checkpoints: CheckpointStore,
    updates: mpsc::UnboundedSender<UiUpdate>,
}

impl Files {
    /// Lists the project's files, which can take a moment in a large one.
    fn send_files(&self) {
        let (id, cwd, updates) = (self.id.clone(), self.cwd.clone(), self.updates.clone());
        tokio::task::spawn_blocking(move || {
            let _ = updates.send(UiUpdate::ProjectFiles(id, project_files(&cwd)));
        });
    }

    fn send_changes(&self) {
        let files = file_diffs(&self.checkpoints, &self.cwd);
        let _ = self.updates.send(UiUpdate::Changes(self.id.clone(), files));
    }
}

/// Does the work, and returns what the user should know about it that no event says.
async fn do_work(
    session: &mut Session,
    work: Work,
    provider: &Connected,
    tools: &BuiltinTools,
    answers: &Answers,
    cancel: CancellationToken,
) -> Option<String> {
    match work {
        Work::Prompt(text) => {
            match named_skill(&text, tools.skills()) {
                Some(input) => {
                    session
                        .call_for_user(&text, "skill", input, tools, cancel.clone())
                        .await;
                    session.continue_turn(provider, tools, answers, cancel).await;
                }
                None => {
                    session.run_turn(&text, provider, tools, answers, cancel).await;
                }
            }
            None
        }
        Work::Again => {
            session.continue_turn(provider, tools, answers, cancel).await;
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
