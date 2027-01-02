//! Streaming adapter for the OpenAI Responses API (`/responses`).

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;

use crate::http;
use crate::provider::{Provider, Request};
use crate::reply::{PendingCall, ReplyDecoder, ReplyEvents};
use crate::reply_stream::reply_stream;
pub use crate::responses_request::{responses_body, responses_body_with};
use crate::sse::{SseEvent, SseParser};

/// OpenAI Responses API provider using Server-Sent Events.
#[derive(Clone)]
pub struct OpenAiResponses {
    provider: String,
    base_url: String,
    api_key: String,
    account_id: Option<String>,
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
            account_id: None,
            client,
        })
    }

    /// Attaches a `ChatGPT-Account-Id` header for ChatGPT subscription OAuth requests.
    pub fn with_account_id(mut self, account_id: Option<String>) -> Self {
        self.account_id = account_id.filter(|id| !id.trim().is_empty());
        self
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        let chatgpt_codex = self.base_url.contains("chatgpt.com/backend-api/codex");
        let mut builder = self
            .client
            .post(format!("{}/responses", self.base_url.trim_end_matches('/')))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(responses_body_with(request, chatgpt_codex).to_string());
        if !self.api_key.trim().is_empty() {
            builder = builder.bearer_auth(&self.api_key);
        }
        if let Some(account_id) = &self.account_id {
            builder = builder.header("ChatGPT-Account-Id", account_id);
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
            None,
            &self.base_url,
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
    /// Whether text or thinking already streamed through deltas.
    saw_text: bool,
    saw_thinking: bool,
    reply: ReplyEvents,
}

impl ResponsesDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            parser: SseParser::new(),
            calls: Vec::new(),
            items: Vec::new(),
            saw_text: false,
            saw_thinking: false,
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
            "response.output_text.delta" | "response.refusal.delta" => {
                self.saw_text |= !delta.is_empty();
                self.reply.text(delta);
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                self.saw_thinking |= !delta.is_empty();
                self.reply.thinking(delta);
            }
            "response.output_item.added" => self.item_added(&value),
            "response.output_item.done" => self.item_done(&value),
            "response.function_call_arguments.delta" => {
                let item = value.get("item_id").and_then(Value::as_str).unwrap_or_default();
                self.call(item).arguments.push_str(delta);
            }
            "response.function_call_arguments.done" => {
                let item = value.get("item_id").and_then(Value::as_str).unwrap_or_default();
                if let Some(arguments) = value.get("arguments").and_then(Value::as_str) {
                    self.call(item).arguments = arguments.to_owned();
                }
            }
            "response.completed" => self.complete(&value),
            "response.incomplete" => self.incomplete(&value),
            "response.failed" => {
                let reason = value.pointer("/response/error/message").and_then(Value::as_str);
                self.reply.fail_mid_reply(reason.unwrap_or("response failed"), true);
            }
            "error" => {
                let reason = value.get("message").and_then(Value::as_str).unwrap_or("stream error");
                self.reply.fail_mid_reply(reason, true);
            }
            _ => {}
        }
    }

    fn incomplete(&mut self, value: &Value) {
        let reason = value
            .pointer("/response/incomplete_details/reason")
            .and_then(Value::as_str);
        if let Some(reason) = reason
            && reason != "max_output_tokens"
        {
            self.reply.fail_mid_reply(reason, false);
            return;
        }
        self.reply.truncated = true;
        self.complete(value);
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
        if item.get("type").and_then(Value::as_str) != Some("function_call") {
            return;
        }
        let key = item
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .or_else(|| item.get("call_id").and_then(Value::as_str))
            .unwrap_or_default();
        let call_id = item.get("call_id").and_then(Value::as_str).unwrap_or_default();
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
        let arguments = item.get("arguments").and_then(Value::as_str).unwrap_or_default();
        let call = self.call(key);
        if !call_id.is_empty() {
            call_id.clone_into(&mut call.id);
        }
        if !name.is_empty() {
            name.clone_into(&mut call.name);
        }
        if call.arguments.is_empty() && !arguments.is_empty() {
            arguments.clone_into(&mut call.arguments);
        }
    }

    fn item_done(&mut self, value: &Value) {
        let Some(item) = value.get("item") else {
            return;
        };
        self.merge_item(item);
        if item.get("type").and_then(Value::as_str) != Some("function_call") {
            return;
        }
        let key = item
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .or_else(|| item.get("call_id").and_then(Value::as_str))
            .unwrap_or_default();
        let call_id = item.get("call_id").and_then(Value::as_str).unwrap_or_default();
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
        let arguments = item.get("arguments").and_then(Value::as_str).unwrap_or_default();
        let call = self.call(key);
        if !call_id.is_empty() {
            call_id.clone_into(&mut call.id);
        }
        if !name.is_empty() {
            name.clone_into(&mut call.name);
        }
        if !arguments.is_empty() {
            arguments.clone_into(&mut call.arguments);
        }
    }

    /// Adds an output item once, preserving any fields a later copy fills in.
    fn merge_item(&mut self, item: &Value) {
        let id = item.get("id").and_then(Value::as_str).filter(|id| !id.is_empty());
        let kind = item.get("type").and_then(Value::as_str);
        let call_id = item.get("call_id").and_then(Value::as_str);
        let existing = self.items.iter().position(|old| match id {
            Some(id) => old.get("id").and_then(Value::as_str) == Some(id),
            None => {
                old.get("type").and_then(Value::as_str) == kind && old.get("call_id").and_then(Value::as_str) == call_id
            }
        });
        let Some(at) = existing else {
            self.items.push(item.clone());
            return;
        };
        let (Some(old), Some(new)) = (self.items[at].as_object_mut(), item.as_object()) else {
            return;
        };
        for (key, value) in new {
            if value.is_null() {
                continue;
            }
            let replace =
                matches!(key.as_str(), "encrypted_content" | "arguments") || old.get(key).is_none_or(Value::is_null);
            if replace {
                old.insert(key.clone(), value.clone());
            }
        }
    }

    /// Reads reasoning and calls from the terminal response when item events were absent.
    fn absorb_output(&mut self, value: &Value) {
        let Some(output) = value.pointer("/response/output").and_then(Value::as_array) else {
            return;
        };
        for item in output {
            self.merge_item(item);
            match item.get("type").and_then(Value::as_str) {
                Some("function_call") => self.absorb_call(item),
                Some("reasoning") if !self.saw_thinking => {
                    if let Some(text) = reasoning_text(item) {
                        self.saw_thinking = true;
                        self.reply.thinking(&text);
                    }
                }
                Some("message") if !self.saw_text => {
                    if let Some(text) = message_text(item) {
                        self.saw_text = true;
                        self.reply.text(&text);
                    }
                }
                _ => {}
            }
        }
    }

    fn absorb_call(&mut self, item: &Value) {
        let item_id = item.get("id").and_then(Value::as_str).filter(|id| !id.is_empty());
        let call_id = item.get("call_id").and_then(Value::as_str).filter(|id| !id.is_empty());
        let at = match item_id {
            Some(id) => self
                .calls
                .iter()
                .position(|(key, _)| key == id)
                .or_else(|| call_id.and_then(|cid| self.calls.iter().position(|(key, _)| key == cid))),
            None => self
                .calls
                .iter()
                .position(|(key, call)| call_id == Some(key.as_str()) || call_id.is_some_and(|id| call.id == id)),
        };
        let at = match at {
            Some(at) => at,
            None => {
                let key = item_id.or(call_id).unwrap_or_default().to_owned();
                self.calls.push((key, PendingCall::default()));
                self.calls.len() - 1
            }
        };
        let call = &mut self.calls[at].1;
        if let Some(id) = call_id {
            id.clone_into(&mut call.id);
        }
        if let Some(name) = item.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()) {
            name.clone_into(&mut call.name);
        }
        if let Some(arguments) = item.get("arguments").and_then(Value::as_str)
            && !arguments.is_empty()
            && call.arguments != arguments
        {
            arguments.clone_into(&mut call.arguments);
        }
    }

    fn complete(&mut self, value: &Value) {
        self.absorb_output(value);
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
        let encrypted = |item: &Value| item["encrypted_content"].as_str().is_some_and(|text| !text.is_empty());
        let whole = thoughts.peek().is_some() && thoughts.all(encrypted);
        let kept = whole.then_some(Value::Array(items));
        self.reply.complete(calls.into_iter().map(|(_, call)| call), kept);
    }
}

fn reasoning_text(item: &Value) -> Option<String> {
    let join = |key: &str| {
        item.get(key)
            .and_then(Value::as_array)
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            })
            .filter(|text| !text.is_empty())
    };
    join("summary").or_else(|| join("content"))
}

fn message_text(item: &Value) -> Option<String> {
    let content = item.get("content").and_then(Value::as_array)?;
    let text: String = content
        .iter()
        .filter_map(|part| part.get("text").or_else(|| part.get("refusal")).and_then(Value::as_str))
        .collect();
    (!text.is_empty()).then_some(text)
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
