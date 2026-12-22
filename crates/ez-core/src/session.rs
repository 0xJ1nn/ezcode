//! A session: the conversation, where it runs, and the events it publishes.

use std::path::PathBuf;

use ez_models::Message;
use ez_protocol::{Event, MemberState, ModelId, TokenUsage};

use crate::bus::EventBus;
use crate::checkpoint::CheckpointStore;
use crate::clock::rfc3339_now;
use crate::config::PermissionRules;
use crate::controls::Controls;
use crate::history::messages_from_events;
use crate::session_log::SessionStore;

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
    /// Accumulated token totals.
    pub total_usage: TokenUsage,
    pub(crate) controls: Controls,
    bus: EventBus,
    log: Option<SessionStore>,
    last_message: u64,
    turn_number: u64,
}

impl Session {
    /// Opens a new session and publishes `session.started`.
    pub fn start(setup: SessionSetup) -> Self {
        let session = Self::new(setup);
        session.emit(Event::SessionStarted {
            session_id: session.id.clone(),
            cwd: session.cwd.display().to_string(),
            model: session.model.clone(),
            at: rfc3339_now(),
        });
        session
    }

    /// Opens a session again from its log, ready for the next message.
    pub fn resume(setup: SessionSetup, events: &[Event]) -> Self {
        let mut session = Self::new(setup);
        session.messages.extend(messages_from_events(events));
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
        Self {
            id: setup.id,
            cwd: setup.cwd,
            model: setup.model,
            messages,
            checkpoints: CheckpointStore::default(),
            total_usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
            },
            controls: Controls::new(setup.rules),
            bus: setup.bus,
            log: setup.log,
            last_message: 0,
            turn_number: 0,
        }
    }

    /// A handle that changes rules and leaves notes while a turn runs.
    pub fn controls(&self) -> Controls {
        self.controls.clone()
    }

    pub(crate) fn begin_turn(&mut self, text: &str) {
        self.turn_number += 1;
        let label: String = text.lines().next().unwrap_or("turn").chars().take(40).collect();
        self.checkpoints.begin_turn(self.turn_number, label);
        self.say(text);
    }

    /// Adds a message from the user to the conversation.
    pub(crate) fn say(&mut self, text: &str) {
        let message_id = self.next_message_id();
        self.messages.push(Message::User { text: text.to_owned() });
        self.emit(Event::MessageUser {
            session_id: self.id.clone(),
            message_id,
            text: text.to_owned(),
        });
    }

    pub(crate) fn count(&mut self, usage: TokenUsage) {
        self.total_usage.input_tokens += usage.input_tokens;
        self.total_usage.output_tokens += usage.output_tokens;
        self.total_usage.cache_read_tokens += usage.cache_read_tokens;
    }

    pub(crate) fn emit(&self, event: Event) {
        if let Some(store) = &self.log {
            let _ = store.append(&self.id, &event);
        }
        self.bus.publish(&event);
    }

    pub(crate) fn emit_status(&self, state: MemberState) {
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
