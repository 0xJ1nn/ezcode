//! Streaming adapter for the Google Gemini Generative Language API (`streamGenerateContent`).

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;

pub use crate::gemini_request::gemini_body;
use crate::http;
use crate::provider::{Provider, Request};
use crate::reply::{PendingCall, ReplyDecoder, ReplyEvents};
use crate::reply_stream::reply_stream;
use crate::sse::SseParser;

/// Google Gemini API provider using Server-Sent Events.
#[derive(Clone)]
pub struct GoogleGemini {
    provider: String,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
}

impl GoogleGemini {
    /// Creates a provider targeting `base_url` (before `/v1beta/models/...`).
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
        let root = base.strip_suffix("/v1beta").unwrap_or(base);
        let url = format!(
            "{root}/v1beta/models/{}:streamGenerateContent?alt=sse",
            request.model.id
        );
        let mut builder = self
            .client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(gemini_body(request).to_string());
        builder = if crate::oauth::is_google_bearer(&self.api_key) {
            builder.bearer_auth(crate::oauth::strip_bearer(&self.api_key))
        } else {
            builder.header("x-goog-api-key", &self.api_key)
        };
        crate::identity::apply(builder, &self.provider, &self.base_url, &request.session_id)
    }
}

impl Provider for GoogleGemini {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let decoder = GeminiDecoder::new(&self.provider, &request.session_id, &request.message_id);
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

/// Decodes Gemini SSE chunks into `ez-protocol` events.
pub struct GeminiDecoder {
    parser: SseParser,
    calls: Vec<PendingCall>,
    /// Every part of the reply as it came, for sending signed thoughts back.
    parts: Vec<Value>,
    /// Whether the model said it was done; a stream that ends before that was cut off.
    done: bool,
    reply: ReplyEvents,
}

impl GeminiDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            parser: SseParser::new(),
            calls: Vec::new(),
            parts: Vec::new(),
            done: false,
            reply: ReplyEvents::new(provider, session_id, message_id),
        }
    }

    fn handle_data(&mut self, data: &str) {
        if self.reply.finished() {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            self.reply.unreadable();
            return;
        };
        if let Some(error) = value.get("error") {
            let reason = error.get("message").and_then(Value::as_str).unwrap_or("stream error");
            let status = error
                .get("code")
                .or_else(|| error.get("status"))
                .and_then(|code| code.as_u64().or_else(|| code.as_str()?.parse().ok()));
            self.reply
                .fail_mid_reply(reason, status.is_none_or(|code| matches!(code, 429 | 500..=599)));
            return;
        }
        if let Some(reason) = value.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
            self.reply.fail(
                format!("the model did not answer; the request was blocked ({reason})"),
                false,
            );
            return;
        }
        if let Some(usage) = value.get("usageMetadata") {
            let get = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            let cached = get("cachedContentTokenCount");
            self.reply.usage = TokenUsage {
                input_tokens: get("promptTokenCount").saturating_sub(cached),
                output_tokens: get("candidatesTokenCount") + get("thoughtsTokenCount"),
                cache_read_tokens: cached,
                cache_write_tokens: 0,
            };
        }
        let Some(candidate) = value.pointer("/candidates/0") else {
            return;
        };
        if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str)
            && !self.finished_with(reason)
        {
            return;
        }
        let parts = candidate.pointer("/content/parts").and_then(Value::as_array);
        for part in parts.into_iter().flatten() {
            self.parts.push(part.clone());
            self.part(part);
        }
    }

    fn finished_with(&mut self, reason: &str) -> bool {
        match reason.to_ascii_uppercase().as_str() {
            "STOP" => {
                self.done = true;
                true
            }
            "MAX_TOKENS" | "CONTINUATION" => {
                self.done = true;
                self.reply.truncated = true;
                true
            }
            other => {
                self.reply.fail_mid_reply(other, false);
                false
            }
        }
    }

    fn part(&mut self, part: &Value) {
        let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            self.reply.thinking(text);
        } else {
            self.reply.text(text);
        }
        if let Some(call) = part.get("functionCall") {
            let text = |key: &str| call.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
            self.calls.push(PendingCall {
                id: text("id"),
                name: text("name"),
                arguments: call.get("args").map(Value::to_string).unwrap_or_default(),
            });
        }
    }
}

impl ReplyDecoder for GeminiDecoder {
    fn push(&mut self, bytes: &[u8]) {
        for event in self.parser.push(bytes) {
            self.handle_data(&event.data);
        }
    }

    fn finish(&mut self) {
        if let Some(event) = self.parser.flush() {
            self.handle_data(&event.data);
        }
        if self.done {
            if self.parts.is_empty() && self.calls.is_empty() {
                self.reply.fail_mid_reply("the model returned an empty reply", true);
                return;
            }
            let parts = std::mem::take(&mut self.parts);
            let signed = parts.iter().any(|part| part.get("thoughtSignature").is_some());
            let kept = signed.then_some(Value::Array(parts));
            self.reply.complete(std::mem::take(&mut self.calls), kept);
        } else {
            self.reply.cut_off();
        }
    }

    fn reply(&mut self) -> &mut ReplyEvents {
        &mut self.reply
    }
}
