//! Decodes OpenAI Chat Completions server-sent events into session events.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::chat_reasoning::{ALIASES, ChatReasoning};
use crate::chat_usage::read_usage;
use crate::reply::{PendingCall, ReplyDecoder, ReplyEvents};
use crate::sse::SseParser;

/// Decodes one Chat Completions reply's server-sent events into the events of its turn.
pub struct ChatDecoder {
    parser: SseParser,
    calls: BTreeMap<u64, PendingCall>,
    /// Whether the model said it was done; some servers then leave out the `[DONE]` marker.
    done: bool,
    reasoning: ChatReasoning,
    reply: ReplyEvents,
}

impl ChatDecoder {
    /// Starts decoding the reply to one message of a session.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            parser: SseParser::new(),
            calls: BTreeMap::new(),
            done: false,
            reasoning: ChatReasoning::default(),
            reply: ReplyEvents::new(provider, session_id, message_id),
        }
    }

    /// Reads one event's data: a JSON chunk of the reply, or the `[DONE]` marker.
    fn event(&mut self, data: &str) {
        let data = data.trim();
        if data.is_empty() || self.reply.finished() {
            return;
        }
        if data == "[DONE]" {
            self.complete();
            return;
        }
        match serde_json::from_str::<Value>(data) {
            Ok(chunk) => self.chunk(&chunk),
            Err(_) => self.reply.unreadable(),
        }
    }

    fn complete(&mut self) {
        let kept = std::mem::take(&mut self.reasoning).kept();
        self.reply.complete(std::mem::take(&mut self.calls).into_values(), kept);
    }

    fn chunk(&mut self, chunk: &Value) {
        let choice = chunk.pointer("/choices/0");
        let usage = chunk.get("usage").filter(|usage| usage.is_object()).or_else(|| {
            choice
                .and_then(|choice| choice.get("usage"))
                .filter(|usage| usage.is_object())
        });
        if let Some(usage) = usage {
            self.reply.usage = read_usage(usage);
        }
        let finish_reason = choice
            .and_then(|choice| choice.get("finish_reason"))
            .and_then(Value::as_str);
        if let Some(error) = chunk.get("error").filter(|error| !error.is_null()) {
            self.fail_mid_reply(error);
            return;
        }
        if let Some(reason) = finish_reason
            && !self.finished_with(reason)
        {
            return;
        }
        let Some(delta) = choice.and_then(|choice| choice.get("delta")) else {
            return;
        };
        self.reasoning.read(delta);
        let thinking = ALIASES.iter().find_map(|field| {
            delta
                .get(*field)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        });
        self.reply.thinking(thinking.unwrap_or_default());
        self.reply.text(text(delta, "/content").unwrap_or_default());
        // Mistral sends a list of typed pieces once the model thinks.
        for piece in delta.get("content").and_then(Value::as_array).into_iter().flatten() {
            let text = |path: &str| piece.pointer(path).and_then(Value::as_str).unwrap_or_default();
            self.reply.thinking(text("/thinking/0/text"));
            self.reply.text(text("/text"));
        }
        let calls = delta.get("tool_calls").and_then(Value::as_array);
        for (position, call) in calls.into_iter().flatten().enumerate() {
            self.call(position as u64, call);
        }
    }

    /// Applies a `finish_reason`; false when the reply ended in an error.
    fn finished_with(&mut self, reason: &str) -> bool {
        match reason.to_ascii_lowercase().as_str() {
            "stop" | "end" | "tool_calls" | "function_call" | "stop_sequence" => {
                self.done = true;
                true
            }
            "length" | "max_tokens" | "max_output_tokens" => {
                self.done = true;
                self.reply.truncated = true;
                true
            }
            "error" => {
                self.fail_mid_reply(&Value::Null);
                false
            }
            "content_filter" => {
                self.reply.fail_mid_reply(reason, false);
                false
            }
            "network_error" => {
                self.reply.fail_mid_reply(reason, true);
                false
            }
            _ => {
                self.reply.fail_mid_reply(reason, false);
                false
            }
        }
    }

    fn call(&mut self, position: u64, call: &Value) {
        let index = call.get("index").and_then(Value::as_u64).unwrap_or(position);
        let pending = self.calls.entry(index).or_default();
        if let Some(id) = text(call, "/id") {
            id.clone_into(&mut pending.id);
        }
        if let Some(name) = text(call, "/function/name") {
            name.clone_into(&mut pending.name);
        }
        pending
            .arguments
            .push_str(text(call, "/function/arguments").unwrap_or_default());
    }

    /// Ends the turn with an error the provider sent inside a reply it had started.
    fn fail_mid_reply(&mut self, error: &Value) {
        let reason = error
            .get("message")
            .unwrap_or(error)
            .as_str()
            .unwrap_or("no reason given");
        // Some gateways send the HTTP status as text.
        let status = error
            .get("code")
            .and_then(|code| code.as_u64().or_else(|| code.as_str()?.parse().ok()));
        // Without a status, the provider had still accepted the request, so it may work again.
        self.reply.fail_mid_reply(reason, status.is_none_or(is_retryable));
    }
}

fn text<'a>(value: &'a Value, path: &str) -> Option<&'a str> {
    value
        .pointer(path)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

impl ReplyDecoder for ChatDecoder {
    fn push(&mut self, bytes: &[u8]) {
        for event in self.parser.push(bytes) {
            self.event(&event.data);
        }
    }

    fn finish(&mut self) {
        if let Some(event) = self.parser.flush() {
            self.event(&event.data);
        }
        if self.done {
            self.complete();
        } else {
            self.reply.cut_off();
        }
    }

    fn reply(&mut self) -> &mut ReplyEvents {
        &mut self.reply
    }
}

/// Whether a request that failed with this HTTP status may work when sent again.
fn is_retryable(status: u64) -> bool {
    matches!(status, 429 | 500..=599)
}
