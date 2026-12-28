//! One turn: ask the model, run the tools it calls, and go on until it is done, stopped or failed.
//!
//! However a turn ends, every tool call has a result, so the next message can always be sent.

use std::path::PathBuf;
use std::time::Duration;

use ez_models::{AnyProvider, Limits, Message, Request, ToolCall, ToolSpec, is_too_long};
use ez_protocol::{Event, MemberState, ModelId, PermissionRules, TokenUsage, ToolResult};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::compact::CompactEnd;
use crate::context::Counted;
use crate::gate::ApprovalGate;
use crate::history::{STOPPED, answer_open_calls, open_calls};
use crate::images::{attached, readable};
use crate::reply::{Reply, StreamEnd, read_reply};
use crate::routes::Asked;
use crate::session::Session;
use crate::site_desk::SiteDesk;

/// How long to wait before each new try when a provider drops a request before replying.
const RETRY_WAITS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(8)];
/// The longest a provider's Retry-After may ask the turn to wait.
const MOST_RETRY_WAIT: Duration = Duration::from_secs(5 * 60);

/// Where a tool call runs, and what it must keep to.
#[derive(Debug, Clone)]
pub struct CallPlace {
    /// The project directory.
    pub cwd: PathBuf,
    /// Stops the call.
    pub cancel: CancellationToken,
    /// The rules of the session, for a tool that comes across files nobody named.
    pub rules: PermissionRules,
    /// Whether a command runs in the sandbox.
    pub fenced: bool,
    /// Where a command in the sandbox asks for a site.
    pub sites: SiteDesk,
    /// Whether the user started the call, rather than the model.
    pub from_user: bool,
}

/// Executes tool calls on behalf of the turn loop.
pub trait ToolExecutor: Send + Sync {
    /// Specifications exposed to the model.
    fn specs(&self) -> Vec<ToolSpec>;
    /// Those a request to a model with these limits carries, when they are not all of them.
    fn offered(&self, _limits: &Limits) -> Vec<ToolSpec> {
        self.specs()
    }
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
        P: AnyProvider,
        T: ToolExecutor,
        G: ApprovalGate,
    {
        let images = attached(user_text, &self.cwd).await;
        self.begin_turn(user_text, images).await;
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
        P: AnyProvider,
        T: ToolExecutor,
        G: ApprovalGate,
    {
        let mut usage = Vec::new();
        let asked = self.chosen(provider);
        let end = self.run_steps(asked, tools, gate, cancel, &mut usage).await;
        self.turn_usage = usage;
        end
    }

    /// Takes what the last finished turn cost with each model whose provider reported it.
    pub fn take_turn_usage(&mut self) -> Vec<(ModelId, TokenUsage)> {
        std::mem::take(&mut self.turn_usage)
    }

    async fn run_steps<T, G>(
        &mut self,
        mut asked: Asked<'_>,
        tools: &T,
        gate: &G,
        cancel: CancellationToken,
        usage: &mut Vec<(ModelId, TokenUsage)>,
    ) -> TurnEnd
    where
        T: ToolExecutor,
        G: ApprovalGate,
    {
        self.repair_cut_off();
        self.hear_start(&cancel).await;
        let mut said: Vec<String> = Vec::new();
        let mut kept_going = false;
        loop {
            // The step begins before the notes are read, so a note that comes in between stops it.
            let step = self.controls.begin_step(&cancel);
            self.read_notes().await;
            if cancel.is_cancelled() || self.hooks_end() {
                return self.stop_turn().await;
            }
            self.emit_status(MemberState::Thinking);
            let (reply, end) = self.ask(&mut asked, tools, &step).await;
            if let Some(cost) = reply.usage {
                add_usage(usage, &asked.model, cost);
            }
            match end {
                StreamEnd::Done => {}
                StreamEnd::Stopped => {
                    self.keep(reply);
                    if cancel.is_cancelled() {
                        return self.stop_turn().await;
                    }
                    self.close_open_calls();
                    continue;
                }
                StreamEnd::Failed {
                    message,
                    retryable,
                    retry_after_ms,
                } => return self.fail_turn(message, retryable, retry_after_ms),
            }
            if !reply.text.trim().is_empty() {
                said.push(reply.text.trim().to_owned());
            }
            let calls = self.keep(reply);
            if calls.is_empty() {
                if self.read_notes().await {
                    continue;
                }
                let last = said.last().cloned().unwrap_or_default();
                if self.hear_stop(kept_going, &last, &cancel).await {
                    kept_going = true;
                    continue;
                }
                if cancel.is_cancelled() {
                    return self.stop_turn().await;
                }
                self.emit_status(MemberState::Idle);
                return TurnEnd::Done(said.join("\n\n"));
            }
            self.emit_status(MemberState::Tool);
            for call in calls {
                if step.is_cancelled() || self.hooks_end() {
                    break;
                }
                let call_id = call.call_id.clone();
                let result = self.run_call(call, &asked, tools, gate, &step).await;
                self.answer(call_id, result);
            }
            if cancel.is_cancelled() {
                return self.stop_turn().await;
            }
            self.close_open_calls();
            self.check_code(&step).await;
            self.read_hook_notes();
        }
    }

    /// Asks for one reply. When the model does not answer, the next one the user named goes on.
    async fn ask<T: ToolExecutor>(
        &mut self,
        asked: &mut Asked<'_>,
        tools: &T,
        cancel: &CancellationToken,
    ) -> (Reply, StreamEnd) {
        loop {
            let (reply, end) = self.ask_model(asked, tools, cancel).await;
            if let Some(end) = self.go_on(asked, reply, end, cancel).await {
                return end;
            }
        }
    }

    /// Asks one model, and asks it again when its provider drops the request before any of the reply arrived.
    async fn ask_model<T: ToolExecutor>(
        &mut self,
        asked: &Asked<'_>,
        tools: &T,
        cancel: &CancellationToken,
    ) -> (Reply, StreamEnd) {
        let mut waits = RETRY_WAITS.iter().zip(1_u32..);
        loop {
            if self.is_full(asked.limits().compact_at) && !cancel.is_cancelled() {
                // When it fails, the request may still fit.
                self.make_room(asked, tools, cancel).await;
            }
            let limits = asked.limits();
            let request = Request {
                session_id: self.id.clone(),
                message_id: self.next_message_id(),
                model: asked.model.clone(),
                messages: readable(&self.messages, &limits),
                tools: offered_tools(&limits, tools),
                effort: self.controls.effort(),
                limits: Limits::default(),
            };
            let stream = asked.stream(request);
            let (reply, end) = read_reply(stream, cancel, |event| self.emit_from(&asked.model, event)).await;
            let StreamEnd::Failed {
                message,
                retryable,
                retry_after_ms,
            } = &end
            else {
                return (reply, end);
            };
            if !reply.is_empty() {
                return (reply, end);
            }
            if is_too_long(message) && self.make_room(asked, tools, cancel).await == CompactEnd::Done {
                continue;
            }
            if !retryable {
                return (reply, end);
            }
            let Some((&fallback, attempt)) = waits.next() else {
                return (reply, end);
            };
            let wait = (*retry_after_ms)
                .map(|ms| Duration::from_millis(ms).min(MOST_RETRY_WAIT))
                .unwrap_or(fallback);
            if asked.has_next() && RETRY_WAITS.last().is_some_and(|longest| wait > *longest) {
                return (reply, end);
            }
            self.emit(Event::SessionRetrying {
                session_id: self.id.clone(),
                message: message.clone(),
                attempt,
                wait_ms: wait.as_millis() as u64,
            });
            tokio::select! {
                () = cancel.cancelled() => return (Reply::default(), StreamEnd::Stopped),
                () = tokio::time::sleep(wait) => {}
            }
        }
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
        self.counted = Counted::new(self.messages.len(), reply.tokens);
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
    pub(crate) fn place(&self, cancel: &CancellationToken, fenced: bool, sites: SiteDesk) -> CallPlace {
        CallPlace {
            cwd: self.cwd.clone(),
            cancel: cancel.clone(),
            rules: self.controls.rules(),
            fenced,
            sites,
            from_user: false,
        }
    }

    /// Ends a turn a crash left open: every call without a result gets one, and the turn closes.
    pub(crate) fn repair_cut_off(&mut self) {
        if !std::mem::take(&mut self.cut_off) {
            return;
        }
        for call_id in open_calls(&self.record) {
            self.emit(Event::ToolResultEvent {
                session_id: self.id.clone(),
                call_id,
                result: refused(STOPPED.to_owned()),
            });
        }
        self.emit_status(MemberState::Idle);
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

    async fn stop_turn(&mut self) -> TurnEnd {
        self.close_open_calls();
        // A note nobody read yet is still part of what the user said.
        self.read_notes().await;
        self.emit(Event::TurnStopped {
            session_id: self.id.clone(),
        });
        self.emit_status(MemberState::Idle);
        TurnEnd::Stopped
    }

    fn fail_turn(&mut self, message: String, retryable: bool, retry_after_ms: Option<u64>) -> TurnEnd {
        self.emit(Event::SessionError {
            session_id: self.id.clone(),
            message: message.clone(),
            retryable,
            retry_after_ms,
        });
        self.emit_status(MemberState::Idle);
        TurnEnd::Failed(message)
    }

    /// Moves notes left during the turn into the conversation, and says whether there were any.
    async fn read_notes(&mut self) -> bool {
        let notes = self.controls.take_notes();
        for note in &notes {
            let images = attached(note, &self.cwd).await;
            self.say(note, images);
        }
        !notes.is_empty()
    }
}

fn add_usage(costs: &mut Vec<(ModelId, TokenUsage)>, model: &ModelId, usage: TokenUsage) {
    match costs.iter_mut().find(|(known, _)| known == model) {
        Some((_, total)) => {
            total.input_tokens = total.input_tokens.saturating_add(usage.input_tokens);
            total.output_tokens = total.output_tokens.saturating_add(usage.output_tokens);
            total.cache_read_tokens = total.cache_read_tokens.saturating_add(usage.cache_read_tokens);
            total.cache_write_tokens = total.cache_write_tokens.saturating_add(usage.cache_write_tokens);
        }
        None => costs.push((model.clone(), usage)),
    }
}

/// The tool specifications a request carries: none for a model that cannot call tools.
pub(crate) fn offered_tools<T: ToolExecutor>(limits: &Limits, tools: &T) -> Vec<ToolSpec> {
    if limits.supports_tools == Some(false) {
        return Vec::new();
    }
    tools.offered(limits)
}

pub(crate) fn refused(message: String) -> ToolResult {
    ToolResult::Error { message }
}
