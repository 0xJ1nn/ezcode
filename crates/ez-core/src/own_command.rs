//! A command the user runs from the prompt. The model sees it and what it printed.

use ez_models::{Message, ToolCall};
use ez_protocol::{Event, MemberState, ToolResult};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::permissions::{CallCheck, Decision, check_permission};
use crate::session::Session;
use crate::site_desk::SiteDesk;
use crate::turn::ToolExecutor;

/// The longest a command may take, in seconds. The user can stop it any time.
const TIMEOUT: u64 = 600;

impl Session {
    /// Runs a command the user typed. It is not asked about, since the user just wrote it, but a deny
    /// rule still holds.
    pub async fn run_command<T: ToolExecutor>(&mut self, command: &str, tools: &T, cancel: CancellationToken) {
        self.begin_turn(&format!("! {command}"));
        self.emit_status(MemberState::Tool);
        let call = ToolCall {
            call_id: format!("own-{}", self.next_message_id()),
            name: "shell".to_owned(),
            input: json!({ "command": command, "timeout_seconds": TIMEOUT }),
        };
        self.emit(Event::ToolCall {
            session_id: self.id.clone(),
            call_id: call.call_id.clone(),
            name: call.name.clone(),
            input: call.input.clone(),
        });
        self.messages.push(Message::Model {
            text: String::new(),
            calls: vec![call.clone()],
            kept: None,
        });
        let check = CallCheck {
            name: &call.name,
            input: &call.input,
            cwd: &self.cwd,
            untrusted: false,
            sandbox: false,
        };
        let result = match check_permission(&self.controls.rules(), check) {
            Decision::Deny { reason } => ToolResult::Error { message: reason },
            Decision::Allow | Decision::Fenced | Decision::Ask(_) | Decision::Check(_) => {
                let before = self.look().await;
                let place = self.place(&cancel, false, SiteDesk::closed());
                let result = tools.execute(&call.name, call.input.clone(), place).await;
                self.note_changes(before).await;
                result
            }
        };
        self.answer(call.call_id, result);
        self.emit_status(MemberState::Idle);
    }
}
