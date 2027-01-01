//! The events one reply turns into, and how it ends. Every decoder writes its reply through this.

use std::collections::VecDeque;

use ez_protocol::{ErrorCause, Event, ModelId, TokenUsage};
use serde_json::Value;

use crate::call_input::{UNREADABLE, call_input};
use crate::refusal::Refusal;

/// A tool call whose arguments are still arriving.
#[derive(Debug, Default)]
pub(crate) struct PendingCall {
    /// The provider's identifier, or empty when it gave none.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// The arguments so far, as JSON text.
    pub arguments: String,
}

/// The events of one reply, in order, and what is known about its end.
pub struct ReplyEvents {
    provider: String,
    session_id: String,
    message_id: String,
    queue: VecDeque<Event>,
    /// What the reply cost, as far as the provider said.
    pub(crate) usage: TokenUsage,
    /// Whether the reply hit the token limit.
    pub(crate) truncated: bool,
    /// The model that replies, once the request is sent.
    model: Option<ModelId>,
    finished: bool,
}

impl ReplyEvents {
    pub(crate) fn new(
        provider: impl Into<String>,
        session_id: impl Into<String>,
        message_id: impl Into<String>,
    ) -> Self {
        Self {
            provider: provider.into(),
            session_id: session_id.into(),
            message_id: message_id.into(),
            queue: VecDeque::new(),
            usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            },
            truncated: false,
            model: None,
            finished: false,
        }
    }

    /// Whether the reply has ended, well or not.
    pub(crate) fn finished(&self) -> bool {
        self.finished
    }

    /// Adds a piece of the reply's text.
    pub(crate) fn text(&mut self, text: &str) {
        if !text.is_empty() {
            self.queue.push_back(Event::MessageDelta {
                session_id: self.session_id.clone(),
                message_id: self.message_id.clone(),
                text: text.to_owned(),
            });
        }
    }

    /// Adds a piece of the model's thinking.
    pub(crate) fn thinking(&mut self, text: &str) {
        if !text.is_empty() {
            self.queue.push_back(Event::ThinkingDelta {
                session_id: self.session_id.clone(),
                message_id: self.message_id.clone(),
                text: text.to_owned(),
            });
        }
    }

    /// Ends the reply: its tool calls in the order the model made them, then what it cost. `kept` is the
    /// reply in the provider's own form, for one that wants it back.
    pub(crate) fn complete(&mut self, calls: impl IntoIterator<Item = PendingCall>, kept: Option<Value>) {
        if self.finished {
            return;
        }
        let mut events = Vec::new();
        // A provider refuses a reply back that is cut short or holds a call it cannot read.
        let mut whole = !self.truncated;
        for (index, call) in calls.into_iter().enumerate() {
            // A call cut short can still read as a complete one, so none of them is safe to run.
            if self.truncated {
                break;
            }
            if call.name.is_empty() {
                self.fail(format!("{} sent a tool call without a name", self.provider), false);
                return;
            }
            let call_id = if call.id.is_empty() {
                format!("call-{}-{index}", self.message_id)
            } else {
                call.id
            };
            let input = call_input(&call.arguments);
            whole &= input.get(UNREADABLE).is_none();
            events.push(Event::ToolCall {
                session_id: self.session_id.clone(),
                call_id,
                name: call.name,
                input,
            });
        }
        if let (true, Some(model), Some(reply)) = (whole, self.model.clone(), kept) {
            events.push(Event::ReplyKept {
                session_id: self.session_id.clone(),
                message_id: self.message_id.clone(),
                model,
                reply,
            });
        }
        events.push(Event::MessageDone {
            session_id: self.session_id.clone(),
            message_id: self.message_id.clone(),
            usage: self.usage,
            truncated: self.truncated,
            model: None,
        });
        self.queue.extend(events);
        self.finished = true;
    }

    /// Ends the reply with an error the reader acts on. The first ending wins.
    pub(crate) fn fail(&mut self, message: String, retryable: bool) {
        let cause = if retryable {
            ErrorCause::NoAnswer
        } else {
            ErrorCause::Other
        };
        self.fail_with(Refusal {
            message,
            retryable,
            cause,
            retry_after: None,
        });
    }

    /// Ends the reply with an error and the provider's hint of how long to wait before another try.
    pub(crate) fn fail_with(&mut self, refusal: Refusal) {
        if self.finished {
            return;
        }
        self.queue.push_back(Event::SessionError {
            session_id: self.session_id.clone(),
            message: refusal.message,
            retryable: refusal.retryable,
            retry_after_ms: refusal
                .retry_after
                .map(|wait| u64::try_from(wait.as_millis()).unwrap_or(u64::MAX)),
            cause: refusal.cause,
        });
        self.finished = true;
    }

    /// Ends the reply with an error the provider sent while replying.
    pub(crate) fn fail_mid_reply(&mut self, reason: &str, retryable: bool) {
        self.fail(
            format!("{} failed during the reply: {reason}", self.provider),
            retryable,
        );
    }

    /// Ends a reply whose stream stopped before the provider said it was done.
    pub(crate) fn cut_off(&mut self) {
        self.fail(
            format!("{} ended the stream before the reply was done", self.provider),
            true,
        );
    }

    /// Ends a reply whose stream held something that is not JSON.
    pub(crate) fn unreadable(&mut self) {
        self.fail(format!("{} sent stream data that is not JSON", self.provider), true);
    }
}

/// Turns the bytes of a provider's reply into events.
pub trait ReplyDecoder {
    /// Reads the next bytes of the body.
    fn push(&mut self, bytes: &[u8]);
    /// The body has ended.
    fn finish(&mut self);
    /// Where the events of the reply gather.
    fn reply(&mut self) -> &mut ReplyEvents;
    /// Names the model that replies, the only one the kept form of the reply goes back to.
    fn for_model(&mut self, model: ModelId) {
        self.reply().model = Some(model);
    }
    /// Takes the next event the body has produced.
    fn next_event(&mut self) -> Option<Event> {
        self.reply().queue.pop_front()
    }
}
