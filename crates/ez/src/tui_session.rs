//! Session construction and JSONL event-to-message replay helpers for the TUI worker.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use ez_core::config::Config;
use ez_core::{EventBus, Session, SessionStore};
use ez_models::Message;
use ez_protocol::{Event, ModelId};

/// Builds the built-in coding system prompt for `cwd`, appending any `AGENTS.md` instructions.
pub fn build_system_prompt(cwd: &Path) -> String {
    let mut prompt = format!(
        "You are ez, a concise coding assistant working inside {}.\n\
         Use the provided tools (read, write, edit, search, git, web, shell) to inspect files, make targeted edits, and run tests to verify your changes before saying done.\n\
         Keep edits minimal, read files before modifying them, and never fabricate command output.",
        cwd.display()
    );
    let agents = ez_core::agents_md::combine_agents_md(&ez_core::agents_md::load_agents_md(None, cwd));
    if !agents.trim().is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(agents.trim());
    }
    prompt
}

/// Starts a new [`Session`] seeded with the built-in system prompt and project `AGENTS.md`.
pub fn make_session(id: &str, cwd: &Path, cfg: &Config, bus: EventBus, log: Option<SessionStore>) -> Session {
    let system = build_system_prompt(cwd);
    Session::start(
        id,
        cwd,
        ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
        cfg.permissions.clone(),
        system,
        bus,
        log,
    )
}

/// Converts stored `ez-protocol` events back into provider [`Message`] history for resume.
pub fn events_to_messages(events: &[Event]) -> Vec<Message> {
    let mut out = Vec::new();
    let mut pending_text = String::new();
    for event in events {
        match event {
            Event::MessageUser { text, .. } => {
                flush_model_text(&mut out, &mut pending_text);
                out.push(Message::User { text: text.clone() });
            }
            Event::MessageDelta { text, .. } => pending_text.push_str(text),
            Event::MessageDone { .. } => flush_model_text(&mut out, &mut pending_text),
            Event::ToolCall {
                call_id, name, input, ..
            } => {
                let text = std::mem::take(&mut pending_text);
                out.push(Message::Model {
                    text,
                    calls: vec![ez_models::ToolCall {
                        call_id: call_id.clone(),
                        name: name.clone(),
                        input: input.clone(),
                    }],
                });
            }
            Event::ToolResultEvent { call_id, result, .. } => out.push(Message::Tool {
                call_id: call_id.clone(),
                result: result.clone(),
            }),
            Event::SessionStarted { .. }
            | Event::ThinkingDelta { .. }
            | Event::Status { .. }
            | Event::SessionError { .. } => {}
        }
    }
    flush_model_text(&mut out, &mut pending_text);
    out
}

fn flush_model_text(out: &mut Vec<Message>, buf: &mut String) {
    if !buf.is_empty() {
        out.push(Message::Model {
            text: std::mem::take(buf),
            calls: Vec::new(),
        });
    }
}

/// Generates a unique session id using Unix seconds and process id.
pub fn new_session_id() -> String {
    format!("s-{}-{}", now_secs(), std::process::id())
}

/// Current Unix timestamp in seconds.
pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
