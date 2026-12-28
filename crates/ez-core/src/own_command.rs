//! What the user runs from the prompt: a command, or a skill. The model sees it and what it printed.

use ez_models::{Message, ToolCall};
use ez_protocol::{Event, MemberState, PermissionMode, PermissionRules, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::images::attached;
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
        let input = json!({ "command": command, "timeout_seconds": TIMEOUT });
        self.call_for_user(&format!("! {command}"), "shell", input, tools, cancel)
            .await;
        self.emit_status(MemberState::Idle);
    }

    /// Opens a turn with a call the user made, as if the model had made it. The model reads the result.
    pub async fn call_for_user<T: ToolExecutor>(
        &mut self,
        text: &str,
        name: &str,
        input: Value,
        tools: &T,
        cancel: CancellationToken,
    ) {
        // A command is for the shell: an `@` in it means nothing here.
        let images = if name == "shell" {
            Vec::new()
        } else {
            attached(text, &self.cwd).await
        };
        self.begin_turn(text, images).await;
        self.emit_status(MemberState::Tool);
        let call = ToolCall {
            call_id: format!("own-{}", self.next_message_id()),
            name: name.to_owned(),
            input,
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
        // Plan mode is for the model. What the user writes runs in every mode.
        let rules = PermissionRules {
            mode: PermissionMode::Ask,
            ..self.controls.rules()
        };
        let result = match check_permission(&rules, check) {
            Decision::Deny { reason } => ToolResult::Error { message: reason },
            Decision::Allow | Decision::Fenced | Decision::Ask(_) | Decision::Check(_) => {
                let running = if name == "shell" {
                    self.begin_command(&cancel).await
                } else {
                    None
                };
                if cancel.is_cancelled() {
                    ToolResult::Error {
                        message: crate::history::STOPPED.to_owned(),
                    }
                } else {
                    let mut place = self.place(&cancel, false, SiteDesk::closed());
                    place.from_user = true;
                    let result = tools.execute(&call.name, call.input.clone(), place).await;
                    self.note_changes(running).await;
                    result
                }
            }
        };
        self.answer(call.call_id, result);
    }
}
