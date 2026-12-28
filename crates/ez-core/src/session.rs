//! A session: the conversation, where it runs, and the events it publishes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use ez_models::Message;
use ez_protocol::{Effort, ErrorCause, Event, Image, MemberState, ModelId, PermissionRules, TokenUsage};
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;

use crate::bus::EventBus;
use crate::changed_files::changed_files;
use crate::checkpoint::{CheckpointStore, label};
use crate::clock::rfc3339_now;
use crate::context::Counted;
use crate::controls::Controls;
use crate::history::{messages_from_events, shapes_conversation};
use crate::neighbours::{Neighbours, RunningCommand};
use crate::session_log::{LogError, SessionLog, SessionStore};
use crate::shadow::{Shadow, Tree, WarmShadow};

/// Everything a session needs to open.
pub struct SessionSetup {
    /// Unique identifier.
    pub id: String,
    /// Project working directory.
    pub cwd: PathBuf,
    /// The model it talks to first.
    pub model: ModelId,
    /// Permission rules from the config.
    pub rules: PermissionRules,
    /// How hard the model is asked to think.
    pub effort: Effort,
    /// Instructions the model reads before the conversation.
    pub system_prompt: String,
    /// Where its events go.
    pub bus: EventBus,
    /// Where its events are kept, when they are.
    pub log: Option<SessionStore>,
}

/// One conversation with a model in a project. [`Session::run_turn`] drives it.
pub struct Session {
    /// Unique identifier.
    pub id: String,
    /// Project working directory.
    pub cwd: PathBuf,
    /// Active model.
    pub model: ModelId,
    /// Conversation sent to the provider.
    pub messages: Vec<Message>,
    /// File checkpoints for rewind.
    pub checkpoints: CheckpointStore,
    /// What the sessions beside this one change at the same time.
    pub(crate) neighbours: Neighbours,
    pub(crate) controls: Controls,
    pub(crate) plans: crate::plan_mode::Plans,
    pub(crate) listening: crate::hooks::Listening,
    pub(crate) checked: crate::code_checks::Checked,
    pub(crate) routes: crate::routes::Routes,
    /// The provider's count of the conversation, until it changes in another way than by growing.
    pub(crate) counted: Option<Counted>,
    bus: EventBus,
    store: Option<SessionStore>,
    /// The session's file, from its first event on.
    log: Option<SessionLog>,
    save_error: Option<String>,
    /// Tells what a command changed. It gets ready while the model reads the first message.
    shadow: OnceCell<Option<Shadow>>,
    getting_ready: Mutex<Option<WarmShadow>>,
    pub(crate) last_message: u64,
    announced: bool,
    /// True when the log ends in the middle of a turn, until the next one begins.
    pub(crate) cut_off: bool,
    /// True once this turn read a web page or used an outside tool, whose text may try to steer the model.
    pub(crate) heard_outside: bool,
    /// What the last finished turn cost with each model, until its surface records it.
    pub(crate) turn_usage: Vec<(ModelId, TokenUsage)>,
    /// The events the conversation can be rebuilt from.
    pub(crate) record: Vec<Event>,
}

impl Session {
    /// Opens a new session. It is announced, and gets a log, with its first message, so a session
    /// nobody writes in leaves nothing behind.
    pub fn start(setup: SessionSetup) -> Self {
        Self::new(setup)
    }

    /// Opens a session again from its log, with the model it last talked to, ready for the next message.
    pub fn resume(setup: SessionSetup, events: &[Event]) -> Self {
        let mut session = Self::new(setup);
        session.announced = true;
        session.listening.again = true;
        session.messages.extend(messages_from_events(events));
        session.record = events
            .iter()
            .filter(|event| shapes_conversation(event))
            .cloned()
            .collect();
        session.plans = crate::plan_mode::Plans::from_events(&session.record);
        if session.checkpoints.turns().is_empty() {
            session.checkpoints.adopt(events);
        }
        if let Some(model) = events.iter().rev().find_map(model_of) {
            session.model = model;
        }
        session.cut_off = events.iter().rev().find_map(under_way).unwrap_or(false);
        session.last_message = events.iter().filter_map(message_number).max().unwrap_or(0);
        session
    }

    fn new(setup: SessionSetup) -> Self {
        let mut messages = Vec::new();
        if !setup.system_prompt.trim().is_empty() {
            messages.push(Message::System {
                text: setup.system_prompt,
            });
        }
        let cwd = setup.cwd.canonicalize().unwrap_or(setup.cwd);
        let checkpoints = match &setup.log {
            Some(log) if crate::session_log::valid_id(&setup.id) => CheckpointStore::open(log.files_dir(&setup.id)),
            _ => CheckpointStore::default(),
        };
        Self {
            id: setup.id,
            cwd,
            model: setup.model,
            messages,
            checkpoints,
            neighbours: setup.log.as_ref().map(|log| log.neighbours.clone()).unwrap_or_default(),
            controls: Controls::new(setup.rules, setup.effort),
            plans: crate::plan_mode::Plans::default(),
            listening: crate::hooks::Listening::default(),
            checked: crate::code_checks::Checked::default(),
            routes: crate::routes::Routes::default(),
            counted: None,
            bus: setup.bus,
            store: setup.log,
            log: None,
            save_error: None,
            shadow: OnceCell::new(),
            getting_ready: Mutex::default(),
            last_message: 0,
            announced: false,
            cut_off: false,
            heard_outside: false,
            turn_usage: Vec::new(),
            record: Vec::new(),
        }
    }

    /// Talks to another model from the next request on.
    pub fn switch_model(&mut self, model: ModelId) {
        self.model = model.clone();
        self.counted = None;
        self.emit(Event::ModelSwitched {
            session_id: self.id.clone(),
            model,
        });
    }

    /// A handle that changes rules and leaves notes while a turn runs.
    pub fn controls(&self) -> Controls {
        self.controls.clone()
    }

    /// Goes back to the end of `turn`: files, conversation and all. 0 is the start of the session.
    /// Returns false without changing anything when there is no later turn. If a file cannot be put back,
    /// other files may already have been restored, while the conversation and checkpoints stay; returns false then too.
    pub async fn rewind(&mut self, turn: u64) -> bool {
        let turns = self.checkpoints.turns();
        let later = turns.iter().find(|point| point.turn > turn);
        let Some(message_id) = later.map(|point| point.message_id.clone()) else {
            return false;
        };
        let changes = self.checkpoints.changes_since_async(turn).await;
        let neighbours = self.neighbours.clone();
        let paths: Vec<PathBuf> = changes.iter().map(|change| change.path.clone()).collect();
        let edits =
            tokio::task::spawn_blocking(move || paths.iter().map(|path| neighbours.edit(path)).collect::<Vec<_>>())
                .await
                .unwrap_or_default();
        let outcome = self.checkpoints.rewind_async(turn).await;
        let _ = tokio::task::spawn_blocking(move || drop(edits)).await;
        let names = |paths: Vec<PathBuf>| -> Vec<String> {
            let short = |path: &PathBuf| path.strip_prefix(&self.cwd).unwrap_or(path).display().to_string();
            paths.iter().map(short).collect()
        };
        let failure = match &outcome {
            None => Some("could not rewind; try rewinding again".to_owned()),
            Some(outcome) if outcome.failed.is_empty() => None,
            Some(outcome) => Some(format!(
                "could not put back {}; try rewinding again",
                names(outcome.failed.clone()).join(", ")
            )),
        };
        if let Some(message) = failure {
            self.emit(Event::SessionError {
                session_id: self.id.clone(),
                message,
                retryable: false,
                retry_after_ms: None,
                cause: ErrorCause::Other,
            });
            self.emit_files().await;
            return false;
        }
        let Some(outcome) = outcome else {
            return false;
        };
        let event = Event::SessionRewound {
            session_id: self.id.clone(),
            turn,
            message_id,
            restored: names(outcome.restored),
            kept: names(outcome.kept),
        };
        self.emit(event);
        self.rewind_plans();
        self.emit_files().await;
        self.messages
            .retain(|message| matches!(message, Message::System { .. }));
        self.messages.extend(messages_from_events(&self.record));
        self.counted = None;
        true
    }

    pub(crate) async fn begin_turn(&mut self, text: &str, images: Vec<Arc<Image>>) {
        self.controls.forget_always();
        self.leave_plan();
        self.get_shadow_ready();
        self.heard_outside = false;
        if !self.announced {
            self.announced = true;
            self.emit(Event::SessionStarted {
                session_id: self.id.clone(),
                cwd: self.cwd.display().to_string(),
                model: self.model.clone(),
                at: rfc3339_now(),
            });
        }
        self.repair_cut_off();
        let message_id = self.say(text, images);
        self.checkpoints.begin_turn_async(message_id, label(text)).await;
    }

    /// Adds a message from the user to the conversation and returns its id.
    pub(crate) fn say(&mut self, text: &str, images: Vec<Arc<Image>>) -> String {
        let message_id = self.next_message_id();
        self.messages.push(Message::User { text: text.to_owned() });
        self.messages.extend(images.iter().cloned().map(Message::Image));
        self.emit(Event::MessageUser {
            session_id: self.id.clone(),
            message_id: message_id.clone(),
            text: text.to_owned(),
            images,
        });
        message_id
    }

    pub(crate) fn emit(&mut self, event: Event) {
        if self.announced
            && let Err(error) = self.save(&event)
        {
            // Said once, by whoever runs the session; the turn itself goes on.
            self.store = None;
            self.save_error = Some(error.to_string());
        }
        self.bus.publish(&event);
        if shapes_conversation(&event) {
            self.record.push(event);
        }
    }

    fn save(&mut self, event: &Event) -> Result<(), LogError> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let log = match &mut self.log {
            Some(log) => log,
            None => self.log.insert(store.open_log(&self.id)?),
        };
        log.append(event)
    }

    /// Reads the project's files once in the background. In a large project that takes seconds, which the
    /// first command would otherwise wait for.
    pub(crate) fn get_shadow_ready(&self) {
        let mut getting_ready = self.getting_ready.lock().unwrap_or_else(PoisonError::into_inner);
        let (Some(store), None, None) = (&self.store, self.shadow.get(), getting_ready.as_ref()) else {
            return;
        };
        let (dir, cwd, id) = (store.shadow_dir(), self.cwd.clone(), self.id.clone());
        *getting_ready = Some(WarmShadow::spawn(dir, cwd, id));
    }

    /// Looks at the files before a command, to see later what it did to them. `None` when stopped or without a log.
    pub(crate) async fn begin_command(&self, cancel: &CancellationToken) -> Option<RunningCommand> {
        let root = self.cwd.clone();
        self.neighbours.command(root, self.look(cancel)).await
    }

    /// The files as they are now, stopping early when `cancel` fires.
    async fn look(&self, cancel: &CancellationToken) -> Option<Tree> {
        if cancel.is_cancelled() {
            return None;
        }
        let get = async {
            let ready = || async {
                let waiting = self.getting_ready.lock().unwrap_or_else(PoisonError::into_inner).take();
                waiting?.wait().await
            };
            self.shadow.get_or_init(ready).await.as_ref()?.take().await
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            tree = get => tree,
        }
    }

    /// Notes what a command changed, now that it is done, so a rewind can take it back.
    pub(crate) async fn note_changes(&mut self, command: Option<RunningCommand>) {
        let Some(command) = command else {
            return;
        };
        // Also after a stop: what the command did until then has to be there for a rewind. Each git call has a time limit.
        let Some(after) = self.look(&CancellationToken::new()).await else {
            return;
        };
        let Some(Some(shadow)) = self.shadow.get() else {
            return;
        };
        let changes = command.changes(shadow, after).await;
        if !changes.is_empty() {
            if let Some(checks) = &self.checked.by {
                checks.touched(changes.iter().map(|(path, _)| path.clone()).collect());
            }
            self.checkpoints.record_changes_async(changes).await;
            self.emit_files().await;
        }
    }

    /// Why the session stopped being saved, the first time it is asked.
    pub fn take_save_error(&mut self) -> Option<String> {
        self.save_error.take()
    }

    /// Tells what the session changed so far.
    pub(crate) async fn emit_files(&mut self) {
        let files = changed_files(&self.checkpoints, &self.cwd).await;
        self.emit(Event::FilesChanged {
            session_id: self.id.clone(),
            files,
        });
    }

    pub(crate) fn emit_status(&mut self, state: MemberState) {
        self.emit(Event::Status {
            session_id: self.id.clone(),
            member: "solo".to_owned(),
            state,
        });
    }

    pub(crate) fn next_message_id(&mut self) -> String {
        self.last_message += 1;
        format!("m-{}", self.last_message)
    }
}

fn model_of(event: &Event) -> Option<ModelId> {
    match event {
        Event::SessionStarted { model, .. } | Event::ModelSwitched { model, .. } => Some(model.clone()),
        _ => None,
    }
}

/// Whether a turn runs after this event. `None` when the event does not tell.
fn under_way(event: &Event) -> Option<bool> {
    match event {
        Event::MessageUser { .. } => Some(true),
        Event::Status { state, .. } => Some(*state != MemberState::Idle),
        _ => None,
    }
}

fn message_number(event: &Event) -> Option<u64> {
    let (Event::MessageUser { message_id, .. }
    | Event::MessageDelta { message_id, .. }
    | Event::ThinkingDelta { message_id, .. }
    | Event::MessageDone { message_id, .. }) = event
    else {
        return None;
    };
    message_id.strip_prefix("m-")?.parse().ok()
}
