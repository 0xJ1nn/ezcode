//! One turn: ask the model, run the tools it calls, and go on until it is done, stopped or failed.
//!
//! However a turn ends, every tool call has a result, so the next message can always be sent.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ez_models::{Limits, Message, Provider, Request, ToolCall, ToolSpec, UNREADABLE};
use ez_protocol::{Event, MemberState, ToolResult};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::config::PermissionRules;
use crate::gate::{ApprovalGate, ApprovalReply};
use crate::history::{STOPPED, answer_open_calls};
use crate::permissions::{CallCheck, Decision, check_permission};
use crate::reply::{Reply, StreamEnd, read_reply};
use crate::session::Session;

/// How long to wait before each new try when a provider drops a request before replying.
const RETRY_WAITS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(8)];

/// Where a tool call runs, and what it must keep to.
#[derive(Debug, Clone)]
pub struct CallPlace {
    /// The project directory.
    pub cwd: PathBuf,
    /// Stops the call.
    pub cancel: CancellationToken,
    /// The rules of the session, for a tool that comes across files nobody named.
    pub rules: PermissionRules,
}

/// Executes tool calls on behalf of the turn loop.
pub trait ToolExecutor: Send + Sync {
    /// Specifications exposed to the model.
    fn specs(&self) -> Vec<ToolSpec>;
    /// Runs a single named tool with its JSON arguments and cancellation token.
    fn execute(
        &self,
        name: &str,
        input: Value,
        place: CallPlace,
    ) -> impl std::future::Future<Output = ToolResult> + Send;
}

/// How a turn ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnEnd {
    /// The model finished; this is everything it said, one paragraph per reply.
    Done(String),
    /// The user stopped it.
    Stopped,
    /// The provider failed, in words the user can act on.
    Failed(String),
}

impl Session {
    /// Sends a message and runs the turn it starts.
    pub async fn run_turn<P, T, G>(
        &mut self,
        user_text: &str,
        provider: &P,
        tools: &T,
        gate: &G,
        cancel: CancellationToken,
    ) -> TurnEnd
    where
        P: Provider,
        T: ToolExecutor,
        G: ApprovalGate,
    {
        self.begin_turn(user_text);
        self.continue_turn(provider, tools, gate, cancel).await
    }

    /// Goes on with the conversation as it stands, which is how a failed turn is tried again.
    pub async fn continue_turn<P, T, G>(
        &mut self,
        provider: &P,
        tools: &T,
        gate: &G,
        cancel: CancellationToken,
    ) -> TurnEnd
    where
        P: Provider,
        T: ToolExecutor,
        G: ApprovalGate,
    {
        let mut said: Vec<String> = Vec::new();
        loop {
            // The step begins before the notes are read, so a note that comes in between stops it.
            let step = self.controls.begin_step(&cancel);
            self.read_notes();
            if cancel.is_cancelled() {
                return self.stop_turn();
            }
            self.emit_status(MemberState::Thinking);
            let (reply, end) = self.ask(provider, tools, &step).await;
            match end {
                StreamEnd::Done => {}
                StreamEnd::Stopped => {
                    self.keep(reply);
                    if cancel.is_cancelled() {
                        return self.stop_turn();
                    }
                    self.close_open_calls();
                    continue;
                }
                StreamEnd::Failed { message, retryable } => return self.fail_turn(message, retryable),
            }
            if !reply.text.trim().is_empty() {
                said.push(reply.text.trim().to_owned());
            }
            let calls = self.keep(reply);
            if calls.is_empty() {
                if self.read_notes() {
                    continue;
                }
                self.emit_status(MemberState::Idle);
                return TurnEnd::Done(said.join("\n\n"));
            }
            self.emit_status(MemberState::Tool);
            for call in calls {
                if step.is_cancelled() {
                    break;
                }
                let call_id = call.call_id.clone();
                let result = self.run_tool(call, tools, gate, &step).await;
                self.answer(call_id, result);
            }
            if cancel.is_cancelled() {
                return self.stop_turn();
            }
            self.close_open_calls();
        }
    }

    /// Asks for one reply, and asks again when the provider drops the request before any of it arrived.
    async fn ask<P: Provider, T: ToolExecutor>(
        &mut self,
        provider: &P,
        tools: &T,
        cancel: &CancellationToken,
    ) -> (Reply, StreamEnd) {
        let mut waits = RETRY_WAITS.iter().zip(1_u32..);
        loop {
            let request = Request {
                session_id: self.id.clone(),
                message_id: self.next_message_id(),
                model: self.model.clone(),
                messages: self.messages.clone(),
                tools: tools.specs(),
                effort: self.controls.effort(),
                limits: Limits::default(),
            };
            let stream = provider.stream(request);
            let (reply, end) = read_reply(stream, cancel, |event| self.emit(event)).await;
            if let Some(usage) = reply.usage {
                self.count(usage);
            }
            let StreamEnd::Failed {
                message,
                retryable: true,
            } = &end
            else {
                return (reply, end);
            };
            if !reply.is_empty() {
                return (reply, end);
            }
            let Some((wait, attempt)) = waits.next() else {
                return (reply, end);
            };
            self.emit(Event::SessionRetrying {
                session_id: self.id.clone(),
                message: message.clone(),
                attempt,
                wait_ms: wait.as_millis() as u64,
            });
            tokio::select! {
                () = cancel.cancelled() => return (Reply::default(), StreamEnd::Stopped),
                () = tokio::time::sleep(*wait) => {}
            }
        }
    }

    async fn run_tool<T: ToolExecutor, G: ApprovalGate>(
        &mut self,
        call: ToolCall,
        tools: &T,
        gate: &G,
        cancel: &CancellationToken,
    ) -> ToolResult {
        if call.input.get(UNREADABLE).is_some() {
            return refused(format!(
                "the arguments for {} are not a JSON object; send the call again",
                call.name
            ));
        }
        let decision = check_permission(
            &self.controls.rules(),
            CallCheck {
                name: &call.name,
                input: &call.input,
                cwd: &self.cwd,
                untrusted: self.read_a_page,
            },
        );
        match decision {
            Decision::Allow => {}
            Decision::Deny { reason } => return refused(reason),
            Decision::Ask(question) if self.controls.always_allows(&question) => {}
            Decision::Ask(question) => {
                self.emit_status(MemberState::NeedsYou);
                let reply = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return refused(STOPPED.to_owned()),
                    reply = gate.approve(&question) => reply,
                };
                self.emit_status(MemberState::Tool);
                match reply {
                    ApprovalReply::AllowOnce => {}
                    ApprovalReply::AllowAlways if !question.untrusted => self.controls.always_allow(&question),
                    ApprovalReply::AllowAlways | ApprovalReply::Deny => {
                        return refused(format!("the user said no to {}", question.target));
                    }
                    ApprovalReply::Reply(text) => return refused(format!("not run; the user said: {text}")),
                }
            }
        }
        let tracked = tracked_file(&self.cwd, &call.name, &call.input);
        if let Some(path) = &tracked {
            self.checkpoints.record_before(path);
        }
        let name = call.name;
        let result = tools.execute(&name, call.input, self.place(cancel)).await;
        self.read_a_page |= name == "web" && matches!(result, ToolResult::Ok { .. });
        if let Some(path) = &tracked {
            self.checkpoints.record_after(path);
            self.emit_files();
        }
        result
    }

    /// Adds a reply to the conversation and hands back the calls it made.
    fn keep(&mut self, reply: Reply) -> Vec<ToolCall> {
        if reply.is_empty() {
            return Vec::new();
        }
        self.messages.push(Message::Model {
            text: reply.text,
            calls: reply.calls.clone(),
            kept: reply.kept,
        });
        reply.calls
    }

    pub(crate) fn answer(&mut self, call_id: String, result: ToolResult) {
        self.emit(Event::ToolResultEvent {
            session_id: self.id.clone(),
            call_id: call_id.clone(),
            result: result.clone(),
        });
        self.messages.push(Message::Tool { call_id, result });
    }

    /// Where this session's calls run.
    pub(crate) fn place(&self, cancel: &CancellationToken) -> CallPlace {
        CallPlace {
            cwd: self.cwd.clone(),
            cancel: cancel.clone(),
            rules: self.controls.rules(),
        }
    }

    /// Gives every call that did not run a result that says so.
    fn close_open_calls(&mut self) {
        for call_id in answer_open_calls(&mut self.messages) {
            self.emit(Event::ToolResultEvent {
                session_id: self.id.clone(),
                call_id,
                result: refused(STOPPED.to_owned()),
            });
        }
    }

    fn stop_turn(&mut self) -> TurnEnd {
        self.close_open_calls();
        // A note nobody read yet is still part of what the user said.
        self.read_notes();
        self.emit(Event::TurnStopped {
            session_id: self.id.clone(),
        });
        self.emit_status(MemberState::Idle);
        TurnEnd::Stopped
    }

    fn fail_turn(&mut self, message: String, retryable: bool) -> TurnEnd {
        self.emit(Event::SessionError {
            session_id: self.id.clone(),
            message: message.clone(),
            retryable,
        });
        self.emit_status(MemberState::Idle);
        TurnEnd::Failed(message)
    }

    /// Moves notes left during the turn into the conversation, and says whether there were any.
    fn read_notes(&mut self) -> bool {
        let notes = self.controls.take_notes();
        for note in &notes {
            self.say(note);
        }
        !notes.is_empty()
    }
}

fn refused(message: String) -> ToolResult {
    ToolResult::Error { message }
}

fn tracked_file(cwd: &Path, name: &str, input: &Value) -> Option<PathBuf> {
    if !matches!(name, "edit" | "write") {
        return None;
    }
    let rel = input.get("path").and_then(Value::as_str)?;
    Some(cwd.join(rel))
}
