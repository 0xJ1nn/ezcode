//! Streaming adapter for the OpenAI Responses API (`/responses`).

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;

use crate::http;
use crate::provider::{Provider, Request};
use crate::reply::{PendingCall, ReplyDecoder, ReplyEvents};
use crate::reply_stream::reply_stream;
pub use crate::responses_request::responses_body;
use crate::sse::{SseEvent, SseParser};

/// OpenAI Responses API provider using Server-Sent Events.
#[derive(Clone)]
pub struct OpenAiResponses {
    provider: String,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
}

impl OpenAiResponses {
    /// Creates a provider targeting `base_url` (before `/responses`) with an API key.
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
        let mut builder = self
            .client
            .post(format!("{}/responses", self.base_url.trim_end_matches('/')))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(responses_body(request).to_string());
        if !self.api_key.trim().is_empty() {
            builder = builder.bearer_auth(&self.api_key);
        }
        crate::identity::apply(builder, &self.provider, &self.base_url, &request.session_id)
    }
}

impl Provider for OpenAiResponses {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let decoder = ResponsesDecoder::new(&self.provider, &request.session_id, &request.message_id);
        reply_stream(
            &self.provider,
            &self.api_key,
            &request.model,
            self.build_request(&request),
            decoder,
        )
    }
}

/// Decodes OpenAI Responses SSE events into `ez-protocol` events.
pub struct ResponsesDecoder {
    parser: SseParser,
    /// The calls in the order the model made them, each with the id its pieces carry.
    calls: Vec<(String, PendingCall)>,
    /// Every finished item of the reply as it came, for sending encrypted reasoning back.
    items: Vec<Value>,
    reply: ReplyEvents,
}

impl ResponsesDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            parser: SseParser::new(),
            calls: Vec::new(),
            items: Vec::new(),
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
        let delta = value.get("delta").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "response.output_text.delta" => self.reply.text(delta),
            "response.reasoning_summary_text.delta" => self.reply.thinking(delta),
            "response.output_item.added" => self.item_added(&value),
            "response.output_item.done" => self.items.extend(value.get("item").cloned()),
            "response.function_call_arguments.delta" => {
                let item = value.get("item_id").and_then(Value::as_str).unwrap_or_default();
                self.call(item).arguments.push_str(delta);
            }
            "response.completed" => self.complete(&value),
            "response.incomplete" => {
                self.reply.truncated = true;
                self.complete(&value);
            }
            "response.failed" => {
                let reason = value.pointer("/response/error/message").and_then(Value::as_str);
                self.reply.fail_mid_reply(reason.unwrap_or("response failed"), true);
            }
            _ => {}
        }
    }

    /// The call an item id stands for, added when it is new.
    fn call(&mut self, item: &str) -> &mut PendingCall {
        let at = self.calls.iter().position(|(id, _)| id == item).unwrap_or_else(|| {
            self.calls.push((item.to_owned(), PendingCall::default()));
            self.calls.len() - 1
        });
        &mut self.calls[at].1
    }

    fn item_added(&mut self, value: &Value) {
        let Some(item) = value.get("item") else {
            return;
        };
        let text = |key: &str| item.get(key).and_then(Value::as_str);
        if text("type") != Some("function_call") {
            return;
        }
        let call = self.call(text("id").or_else(|| text("call_id")).unwrap_or_default());
        call.id = text("call_id").unwrap_or_default().to_owned();
        call.name = text("name").unwrap_or_default().to_owned();
    }

    fn complete(&mut self, value: &Value) {
        if let Some(usage) = value.pointer("/response/usage") {
            let get = |path: &str| usage.pointer(path).and_then(Value::as_u64).unwrap_or(0);
            let cached = get("/input_tokens_details/cached_tokens");
            self.reply.usage = TokenUsage {
                input_tokens: get("/input_tokens").saturating_sub(cached),
                output_tokens: get("/output_tokens"),
                cache_read_tokens: cached,
                cache_write_tokens: 0,
            };
        }
        let calls = std::mem::take(&mut self.calls);
        let items = std::mem::take(&mut self.items);
        let mut thoughts = items.iter().filter(|item| item["type"] == "reasoning").peekable();
        // Reasoning that is not in the item stayed with the provider, which was told to keep nothing.
        let whole = thoughts.peek().is_some() && thoughts.all(|item| item["encrypted_content"].is_string());
        let kept = whole.then_some(Value::Array(items));
        self.reply.complete(calls.into_iter().map(|(_, call)| call), kept);
    }
}

impl ReplyDecoder for ResponsesDecoder {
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
