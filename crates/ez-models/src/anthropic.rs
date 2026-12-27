//! Streaming adapter for the Anthropic Messages API with prompt caching breakpoints.

use std::collections::BTreeMap;

use ez_protocol::Event;
use futures_core::Stream;
use serde_json::Value;

pub use crate::anthropic_request::anthropic_body;
use crate::call_input::call_input;
use crate::http;
use crate::provider::{Provider, Request};
use crate::reply::{PendingCall, ReplyDecoder, ReplyEvents};
use crate::reply_stream::reply_stream;
use crate::sse::{SseEvent, SseParser};

const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Anthropic Messages API provider supporting prompt caching and extended thinking streams.
#[derive(Clone)]
pub struct AnthropicMessages {
    provider: String,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
}

impl AnthropicMessages {
    /// Creates a provider targeting `base_url` (before `/v1/messages`) with an API key.
    pub fn new(
        provider: impl Into<String>,
        base_url: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Result<Self, reqwest::Error> {
        let client = http::client()?;
        Ok(Self {
            provider: provider.into(),
            base_url: base_url.into(),
            api_key: api_key.into(),
            client,
        })
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        let base = self.base_url.trim_end_matches('/');
        let root = base.strip_suffix("/v1").unwrap_or(base);
        let builder = self
            .client
            .post(format!("{root}/v1/messages"))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(anthropic_body(request).to_string());
        crate::identity::apply(builder, &self.provider, &self.base_url, &request.session_id)
    }
}

impl Provider for AnthropicMessages {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let decoder = AnthropicDecoder::new(&self.provider, &request.session_id, &request.message_id);
        reply_stream(
            &self.provider,
            &self.api_key,
            &request.model,
            self.build_request(&request),
            None,
            &self.base_url,
            decoder,
        )
    }
}

/// Decodes Anthropic Messages SSE events into `ez-protocol` events.
pub struct AnthropicDecoder {
    parser: SseParser,
    calls: BTreeMap<u64, PendingCall>,
    /// Every block of the reply as it came, for sending signed thinking back.
    blocks: BTreeMap<u64, Value>,
    reply: ReplyEvents,
}

impl AnthropicDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            parser: SseParser::new(),
            calls: BTreeMap::new(),
            blocks: BTreeMap::new(),
            reply: ReplyEvents::new(provider, session_id, message_id),
        }
    }

    fn handle_event(&mut self, sse: SseEvent) {
        if self.reply.finished() {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(&sse.data) else {
            self.reply.unreadable();
            return;
        };
        let kind = sse
            .event
            .as_deref()
            .or_else(|| value.get("type").and_then(Value::as_str))
            .unwrap_or_default();
        match kind {
            "message_start" => {
                if let Some(usage) = value.get("message").and_then(|m| m.get("usage")) {
                    self.merge_usage(usage);
                }
            }
            "content_block_start" => self.start_block(&value),
            "content_block_delta" => self.delta_block(&value),
            "message_delta" => {
                if let Some(usage) = value.get("usage") {
                    self.merge_usage(usage);
                }
                let stop = value.pointer("/delta/stop_reason").and_then(Value::as_str);
                self.reply.truncated |= matches!(stop, Some("max_tokens" | "model_context_window_exceeded"));
            }
            "message_stop" => self.complete(),
            "error" => {
                let reason = value.pointer("/error/message").and_then(Value::as_str);
                self.reply
                    .fail_mid_reply(reason.unwrap_or("unknown stream error"), true);
            }
            _ => {}
        }
    }

    fn start_block(&mut self, value: &Value) {
        let index = value.get("index").and_then(Value::as_u64).unwrap_or(0);
        let Some(block) = value.get("content_block") else {
            return;
        };
        let text = |key: &str| block.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        if text("type") == "tool_use" {
            let call = self.calls.entry(index).or_default();
            call.id = text("id");
            call.name = text("name");
        }
        self.blocks.insert(index, block.clone());
    }

    fn delta_block(&mut self, value: &Value) {
        let index = value.get("index").and_then(Value::as_u64).unwrap_or(0);
        let Some(delta) = value.get("delta") else {
            return;
        };
        let text = |key: &str| delta.get(key).and_then(Value::as_str).unwrap_or_default();
        match text("type") {
            "text_delta" => {
                self.grow(index, "text", text("text"));
                self.reply.text(text("text"));
            }
            "thinking_delta" => {
                self.grow(index, "thinking", text("thinking"));
                self.reply.thinking(text("thinking"));
            }
            "signature_delta" => self.grow(index, "signature", text("signature")),
            "input_json_delta" => {
                let call = self.calls.entry(index).or_default();
                call.arguments.push_str(text("partial_json"));
            }
            _ => {}
        }
    }

    /// Adds a piece to one text of a block.
    fn grow(&mut self, index: u64, key: &str, piece: &str) {
        let Some(block) = self.blocks.get_mut(&index).and_then(Value::as_object_mut) else {
            return;
        };
        if let Value::String(text) = block.entry(key).or_insert_with(|| Value::String(String::new())) {
            text.push_str(piece);
        }
    }

    fn complete(&mut self) {
        let mut blocks = std::mem::take(&mut self.blocks);
        for (index, call) in &self.calls {
            if let Some(block) = blocks.get_mut(index) {
                block["input"] = call_input(&call.arguments);
            }
        }
        // A text block with nothing in it is refused.
        blocks.retain(|_, block| block["type"] != "text" || block["text"] != "");
        let thinks = |block: &Value| matches!(block["type"].as_str(), Some("thinking" | "redacted_thinking"));
        let kept = blocks
            .values()
            .any(thinks)
            .then(|| Value::Array(blocks.into_values().collect()));
        self.reply.complete(std::mem::take(&mut self.calls).into_values(), kept);
    }

    fn merge_usage(&mut self, usage: &Value) {
        let get = |key: &str| usage.get(key).and_then(Value::as_u64);
        let known = &mut self.reply.usage;
        // Claude counts what it writes to the cache apart from the rest of the input.
        let plain = known.input_tokens - known.cache_write_tokens;
        known.cache_write_tokens = get("cache_creation_input_tokens").unwrap_or(known.cache_write_tokens);
        known.input_tokens = get("input_tokens").unwrap_or(plain) + known.cache_write_tokens;
        known.output_tokens = get("output_tokens").unwrap_or(known.output_tokens);
        known.cache_read_tokens = get("cache_read_input_tokens").unwrap_or(known.cache_read_tokens);
    }
}

impl ReplyDecoder for AnthropicDecoder {
    fn push(&mut self, bytes: &[u8]) {
        for event in self.parser.push(bytes) {
            self.handle_event(event);
        }
    }

    fn finish(&mut self) {
        if let Some(event) = self.parser.flush() {
            self.handle_event(event);
        }
        self.reply.cut_off();
    }

    fn reply(&mut self) -> &mut ReplyEvents {
        &mut self.reply
    }
}

#[cfg(test)]
mod tests {
    use super::AnthropicMessages;
    use crate::effort::Effort;
    use crate::provider::{Limits, Request};
    use ez_protocol::ModelId;

    #[test]
    fn a_v1_base_address_does_not_double_the_version() {
        let request = Request {
            session_id: "s".to_owned(),
            message_id: "m".to_owned(),
            model: ModelId {
                provider: "anthropic".to_owned(),
                id: "claude-sonnet-5-5".to_owned(),
            },
            messages: Vec::new(),
            tools: Vec::new(),
            effort: Effort::Medium,
            limits: Limits::default(),
        };
        let provider = AnthropicMessages::new("anthropic", "https://api.anthropic.com/v1", "key");
        let Ok(provider) = provider else { return };
        let built = provider.build_request(&request).build();
        assert!(built.is_ok());
        let url = built.ok().map(|request| request.url().to_string());
        assert_eq!(url.as_deref(), Some("https://api.anthropic.com/v1/messages"));
    }
}
