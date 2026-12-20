//! The core session turn loop: stream model replies, gate tools, steer, queue, and log events.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ez_models::{Message, Provider, Request, ToolCall, ToolSpec};
use ez_protocol::{Event, MemberState, ModelId, TokenUsage, ToolResult};
use futures_core::Stream;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::bus::EventBus;
use crate::checkpoint::CheckpointStore;
use crate::config::PermissionRules;
use crate::permissions::{CallCheck, Decision, check_permission};
use crate::session_log::SessionStore;

/// User choice when prompted for permission on a tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalReply {
    /// Run this call once.
    AllowOnce,
    /// Allow this pattern in future calls and run now.
    AllowAlways,
    /// Refuse the call and tell the model why.
    Deny,
}

/// Callback invoked whenever policy returns `Decision::Ask`.
pub trait ApprovalGate: Send + Sync {
    /// Requests a decision from the active surface (`ez-tui` prompt or CLI flag).
    fn approve(&self, summary: &str, untrusted: bool) -> impl std::future::Future<Output = ApprovalReply> + Send;
}

/// Default gate that automatically denies any action needing approval (used in headless mode).
#[derive(Debug, Default, Clone, Copy)]
pub struct DenyAllGate;

impl ApprovalGate for DenyAllGate {
    async fn approve(&self, _summary: &str, _untrusted: bool) -> ApprovalReply {
        ApprovalReply::Deny
    }
}

/// Gate that allows non-untrusted actions once (used when the user passes `--yes` or in tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowTrustedGate;

impl ApprovalGate for AllowTrustedGate {
    async fn approve(&self, _summary: &str, untrusted: bool) -> ApprovalReply {
        if untrusted {
            ApprovalReply::Deny
        } else {
            ApprovalReply::AllowOnce
        }
    }
}

/// Executes tool calls on behalf of the turn loop.
pub trait ToolExecutor: Send + Sync {
    /// Specifications exposed to the model.
    fn specs(&self) -> Vec<ToolSpec>;
    /// Runs a single named tool with validated JSON arguments and cancellation token.
    fn execute(
        &self,
        name: &str,
        input: Value,
        cwd: PathBuf,
        cancel: CancellationToken,
    ) -> impl std::future::Future<Output = ToolResult> + Send;
}

/// Stateful session coordinator driving turns and publishing events.
pub struct Session {
    /// Unique identifier for this session.
    pub id: String,
    /// Project working directory.
    pub cwd: PathBuf,
    /// Active model.
    pub model: ModelId,
    /// Active permission rules (updated when the user switches mode or grants `always`).
    pub permissions: PermissionRules,
    /// Conversation history sent to providers.
    pub messages: Vec<Message>,
    /// Broadcast bus receiving every session event.
    pub bus: EventBus,
    /// Optional append-only JSONL log store.
    pub log: Option<SessionStore>,
    /// File checkpoints for rewind.
    pub checkpoints: CheckpointStore,
    /// Accumulated token totals.
    pub total_usage: TokenUsage,
    steer_queue: Arc<Mutex<VecDeque<String>>>,
    next_msg_id: u64,
    turn_number: u64,
}

impl Session {
    /// Opens a new session, publishes `session.started`, and seeds system instructions.
    pub fn start(
        id: impl Into<String>,
        cwd: impl Into<PathBuf>,
        model: ModelId,
        permissions: PermissionRules,
        system_prompt: impl Into<String>,
        bus: EventBus,
        log: Option<SessionStore>,
    ) -> Self {
        let id = id.into();
        let cwd = cwd.into();
        let system = system_prompt.into();
        let mut messages = Vec::new();
        if !system.trim().is_empty() {
            messages.push(Message::System { text: system });
        }
        let session = Self {
            id: id.clone(),
            cwd: cwd.clone(),
            model: model.clone(),
            permissions,
            messages,
            bus,
            log,
            checkpoints: CheckpointStore::default(),
            total_usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
            },
            steer_queue: Arc::new(Mutex::new(VecDeque::new())),
            next_msg_id: 1,
            turn_number: 0,
        };
        session.emit(Event::SessionStarted {
            session_id: id,
            cwd: cwd.display().to_string(),
            model,
            at: rfc3339_now(),
        });
        session
    }

    /// Queues a steering note inserted before the next provider request inside an active turn.
    pub fn steer(&self, text: impl Into<String>) {
        if let Ok(mut guard) = self.steer_queue.lock() {
            guard.push_back(text.into());
        }
    }

    /// Runs one complete user turn, looping across tool calls until the model finishes or cancels.
    pub async fn run_turn<P, T, G>(
        &mut self,
        user_text: &str,
        provider: &P,
        tools: &T,
        gate: &G,
        cancel: CancellationToken,
    ) -> Result<String, String>
    where
        P: Provider,
        T: ToolExecutor,
        G: ApprovalGate,
    {
        self.turn_number += 1;
        let label: String = user_text.lines().next().unwrap_or("turn").chars().take(40).collect();
        self.checkpoints.begin_turn(self.turn_number, label);
        let user_msg_id = self.alloc_msg_id();
        self.messages.push(Message::User {
            text: user_text.to_owned(),
        });
        self.emit(Event::MessageUser {
            session_id: self.id.clone(),
            message_id: user_msg_id,
            text: user_text.to_owned(),
        });

        let mut final_reply = String::new();
        loop {
            self.drain_steer();
            if cancel.is_cancelled() {
                self.emit_status(MemberState::Idle);
                return Err("turn cancelled".to_owned());
            }
            self.emit_status(MemberState::Thinking);
            let msg_id = self.alloc_msg_id();
            let request = Request {
                session_id: self.id.clone(),
                message_id: msg_id,
                model: self.model.clone(),
                messages: self.messages.clone(),
                tools: tools.specs(),
            };
            let turn = self.consume_stream(provider.stream(request), &cancel).await?;
            final_reply.push_str(&turn.text);
            self.messages.push(Message::Model {
                text: turn.text,
                calls: turn.calls.clone(),
            });
            if turn.calls.is_empty() {
                self.emit_status(MemberState::Idle);
                return Ok(final_reply);
            }
            self.emit_status(MemberState::Tool);
            for call in turn.calls {
                if cancel.is_cancelled() {
                    self.emit_status(MemberState::Idle);
                    return Err("turn cancelled".to_owned());
                }
                let result = self.run_tool(call.clone(), tools, gate, &cancel).await;
                self.emit(Event::ToolResultEvent {
                    session_id: self.id.clone(),
                    call_id: call.call_id.clone(),
                    result: result.clone(),
                });
                self.messages.push(Message::Tool {
                    call_id: call.call_id,
                    result,
                });
            }
        }
    }

    async fn consume_stream(
        &mut self,
        stream: impl Stream<Item = Event> + Send,
        cancel: &CancellationToken,
    ) -> Result<StreamReply, String> {
        let mut pinned = std::pin::pin!(stream);
        let mut text = String::new();
        let mut calls = Vec::new();
        loop {
            let next = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err("turn cancelled".to_owned()),
                item = poll_fn(|cx| pinned.as_mut().poll_next(cx)) => item,
            };
            let Some(event) = next else {
                break;
            };
            match &event {
                Event::MessageDelta { text: chunk, .. } => text.push_str(chunk),
                Event::ToolCall {
                    call_id, name, input, ..
                } => calls.push(ToolCall {
                    call_id: call_id.clone(),
                    name: name.clone(),
                    input: input.clone(),
                }),
                Event::MessageDone { usage, .. } => {
                    self.total_usage.input_tokens += usage.input_tokens;
                    self.total_usage.output_tokens += usage.output_tokens;
                    self.total_usage.cache_read_tokens += usage.cache_read_tokens;
                }
                Event::SessionError { message, .. } => {
                    self.emit(event.clone());
                    self.emit_status(MemberState::Idle);
                    return Err(message.clone());
                }
                Event::SessionStarted { .. }
                | Event::MessageUser { .. }
                | Event::ThinkingDelta { .. }
                | Event::Status { .. }
                | Event::ToolResultEvent { .. } => {}
            }
            self.emit(event);
        }
        Ok(StreamReply { text, calls })
    }

    async fn run_tool<T: ToolExecutor, G: ApprovalGate>(
        &mut self,
        call: ToolCall,
        tools: &T,
        gate: &G,
        cancel: &CancellationToken,
    ) -> ToolResult {
        let decision = check_permission(
            &self.permissions,
            CallCheck {
                name: &call.name,
                input: &call.input,
                untrusted: false,
            },
        );
        match decision {
            Decision::Allow => {}
            Decision::Deny { reason } => return ToolResult::Error { message: reason },
            Decision::Ask { summary, untrusted } => {
                self.emit_status(MemberState::NeedsYou);
                let reply = gate.approve(&summary, untrusted).await;
                self.emit_status(MemberState::Tool);
                match reply {
                    ApprovalReply::AllowOnce => {}
                    ApprovalReply::AllowAlways if !untrusted => {
                        self.permissions.allow.push(summary);
                    }
                    ApprovalReply::AllowAlways | ApprovalReply::Deny => {
                        return ToolResult::Error {
                            message: format!("permission denied for {summary}"),
                        };
                    }
                }
            }
        }
        let tracked = tracked_file(&self.cwd, &call.name, &call.input);
        if let Some(path) = &tracked {
            self.checkpoints.record_before(path);
        }
        let result = tools
            .execute(&call.name, call.input, self.cwd.clone(), cancel.clone())
            .await;
        if let Some(path) = &tracked {
            self.checkpoints.record_after(path);
        }
        result
    }

    fn drain_steer(&mut self) {
        let notes: Vec<String> = match self.steer_queue.lock() {
            Ok(mut guard) => guard.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        for note in notes {
            let msg_id = self.alloc_msg_id();
            self.messages.push(Message::User { text: note.clone() });
            self.emit(Event::MessageUser {
                session_id: self.id.clone(),
                message_id: msg_id,
                text: note,
            });
        }
    }

    fn emit(&self, event: Event) {
        if let Some(store) = &self.log {
            let _ = store.append(&self.id, &event);
        }
        self.bus.publish(event);
    }

    fn emit_status(&self, state: MemberState) {
        self.emit(Event::Status {
            session_id: self.id.clone(),
            member: "solo".to_owned(),
            state,
        });
    }

    fn alloc_msg_id(&mut self) -> String {
        let id = format!("m-{}", self.next_msg_id);
        self.next_msg_id += 1;
        id
    }
}

struct StreamReply {
    text: String,
    calls: Vec<ToolCall>,
}

fn tracked_file(cwd: &std::path::Path, name: &str, input: &Value) -> Option<PathBuf> {
    if !matches!(name, "edit" | "write") {
        return None;
    }
    let rel = input.get("path").and_then(Value::as_str)?;
    Some(cwd.join(rel))
}

/// Formats the current UTC Unix timestamp as a deterministic RFC 3339-compatible string.
pub fn rfc3339_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    let sec = tod % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

// Howard Hinnant's civil_from_days algorithm (public domain).
fn civil_from_days(z: i64) -> (i64, u64, u64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}
