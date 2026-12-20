//! Streaming adapter for the Google Gemini Generative Language API (`streamGenerateContent`).

use std::collections::VecDeque;
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use ez_protocol::{Event, TokenUsage, ToolResult};
use futures_core::Stream;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::provider::{Message, Provider, Request};
use crate::sse::{SseParser, is_retryable_status, status_error};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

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
        let client = reqwest::Client::builder().connect_timeout(CONNECT_TIMEOUT).build()?;
        Ok(Self {
            provider: provider.into(),
            base_url: base_url.into(),
            api_key: api_key.into(),
            client,
        })
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
            self.base_url.trim_end_matches('/'),
            request.model.id
        );
        self.client
            .post(url)
            .header("x-goog-api-key", &self.api_key)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(gemini_body(request).to_string())
    }

    async fn run(&self, request: Request, sender: mpsc::Sender<Event>) {
        let mut decoder = GeminiDecoder::new(&self.provider, &request.session_id, &request.message_id);
        let response = match self.build_request(&request).send().await {
            Ok(response) => response,
            Err(error) => {
                decoder.fail(format!("{} could not be read: {error}", self.provider), true);
                send_all(&sender, &mut decoder).await;
                return;
            }
        };
        decoder.status(response.status().as_u16());
        let mut body = std::pin::pin!(response.bytes_stream());
        loop {
            if !decoder.finished {
                match poll_fn(|cx| body.as_mut().poll_next(cx)).await {
                    Some(Ok(bytes)) => decoder.push(&bytes),
                    Some(Err(error)) => {
                        decoder.fail(format!("{} could not be read: {error}", self.provider), true);
                    }
                    None => decoder.finish(),
                }
            }
            if !send_all(&sender, &mut decoder).await || decoder.finished {
                return;
            }
        }
    }
}

impl Provider for GoogleGemini {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let (sender, receiver) = mpsc::channel(64);
        let provider = self.clone();
        tokio::spawn(async move {
            provider.run(request, sender).await;
        });
        Events { receiver }
    }
}

struct Events {
    receiver: mpsc::Receiver<Event>,
}

impl Stream for Events {
    type Item = Event;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Event>> {
        self.get_mut().receiver.poll_recv(cx)
    }
}

async fn send_all(sender: &mpsc::Sender<Event>, decoder: &mut GeminiDecoder) -> bool {
    while let Some(event) = decoder.next_event() {
        if sender.send(event).await.is_err() {
            return false;
        }
    }
    true
}

/// Builds a Gemini `generateContent` JSON request body.
pub fn gemini_body(request: &Request) -> Value {
    let mut system_parts = Vec::new();
    let mut contents = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system_parts.push(json!({ "text": text })),
            Message::User { text } => contents.push(json!({
                "role": "user",
                "parts": [{ "text": text }],
            })),
            Message::Model { text, calls } => {
                let mut parts = Vec::new();
                if !text.is_empty() {
                    parts.push(json!({ "text": text }));
                }
                for call in calls {
                    parts.push(json!({
                        "functionCall": { "name": call.name, "args": call.input }
                    }));
                }
                contents.push(json!({ "role": "model", "parts": parts }));
            }
            Message::Tool { call_id, result } => {
                let response = match result {
                    ToolResult::Ok { output } => json!({ "output": output }),
                    ToolResult::Error { message } => json!({ "error": message }),
                };
                contents.push(json!({
                    "role": "user",
                    "parts": [{
                        "functionResponse": { "name": call_id, "response": response }
                    }],
                }));
            }
        }
    }
    let mut body = json!({ "contents": contents });
    if !system_parts.is_empty() {
        body["systemInstruction"] = json!({ "parts": system_parts });
    }
    if !request.tools.is_empty() {
        let decls: Vec<Value> = request
            .tools
            .iter()
            .map(|spec| {
                json!({
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": spec.input_schema,
                })
            })
            .collect();
        body["tools"] = json!([{ "functionDeclarations": decls }]);
    }
    body
}

/// Decodes Gemini SSE chunks into `ez-protocol` events.
pub struct GeminiDecoder {
    provider: String,
    session_id: String,
    message_id: String,
    parser: SseParser,
    usage: TokenUsage,
    truncated: bool,
    calls: Vec<(String, Value)>,
    queue: VecDeque<Event>,
    pub(crate) finished: bool,
}

impl GeminiDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            session_id: session_id.into(),
            message_id: message_id.into(),
            parser: SseParser::new(),
            usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
            },
            truncated: false,
            calls: Vec::new(),
            queue: VecDeque::new(),
            finished: false,
        }
    }

    /// Records the HTTP status code and ends the stream on non-2xx responses.
    pub fn status(&mut self, status: u16) {
        if !(200..300).contains(&status) {
            self.fail(status_error(&self.provider, status), is_retryable_status(status));
        }
    }

    /// Feeds the next chunk of the response body.
    pub fn push(&mut self, bytes: &[u8]) {
        for event in self.parser.push(bytes) {
            if self.finished {
                return;
            }
            self.handle_data(&event.data);
        }
    }

    /// Finalizes the stream after EOF, emitting accumulated tool calls and `message.done`.
    pub fn finish(&mut self) {
        if let Some(event) = self.parser.flush()
            && !self.finished
        {
            self.handle_data(&event.data);
        }
        if self.finished {
            return;
        }
        if !self.truncated {
            let calls = std::mem::take(&mut self.calls);
            for (idx, (name, input)) in calls.into_iter().enumerate() {
                self.queue.push_back(Event::ToolCall {
                    session_id: self.session_id.clone(),
                    call_id: format!("call-{}-{idx}", self.message_id),
                    name,
                    input,
                });
            }
        }
        self.queue.push_back(Event::MessageDone {
            session_id: self.session_id.clone(),
            message_id: self.message_id.clone(),
            usage: self.usage,
            truncated: self.truncated,
        });
        self.finished = true;
    }

    /// Pops the next ready session event.
    pub fn next_event(&mut self) -> Option<Event> {
        self.queue.pop_front()
    }

    fn handle_data(&mut self, data: &str) {
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            self.fail(format!("{} sent non-JSON stream data", self.provider), true);
            return;
        };
        if let Some(err) = value.get("error") {
            let msg = err.get("message").and_then(Value::as_str).unwrap_or("stream error");
            self.fail(format!("{} failed during the reply: {msg}", self.provider), true);
            return;
        }
        if let Some(usage) = value.get("usageMetadata") {
            let get = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            let cached = get("cachedContentTokenCount");
            self.usage = TokenUsage {
                input_tokens: get("promptTokenCount").saturating_sub(cached),
                output_tokens: get("candidatesTokenCount"),
                cache_read_tokens: cached,
            };
        }
        let Some(candidate) = value
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|list| list.first())
        else {
            return;
        };
        if candidate.get("finishReason").and_then(Value::as_str) == Some("MAX_TOKENS") {
            self.truncated = true;
        }
        let Some(parts) = candidate
            .get("content")
            .and_then(|c| c.get("parts"))
            .and_then(Value::as_array)
        else {
            return;
        };
        for part in parts {
            let is_thought = part.get("thought").and_then(Value::as_bool).unwrap_or(false);
            if let Some(text) = part.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                let event = if is_thought {
                    Event::ThinkingDelta {
                        session_id: self.session_id.clone(),
                        message_id: self.message_id.clone(),
                        text: text.to_owned(),
                    }
                } else {
                    Event::MessageDelta {
                        session_id: self.session_id.clone(),
                        message_id: self.message_id.clone(),
                        text: text.to_owned(),
                    }
                };
                self.queue.push_back(event);
            }
            if let Some(call) = part.get("functionCall")
                && let Some(name) = call.get("name").and_then(Value::as_str)
            {
                let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
                self.calls.push((name.to_owned(), args));
            }
        }
    }

    pub(crate) fn fail(&mut self, message: String, retryable: bool) {
        if self.finished {
            return;
        }
        self.queue.push_back(Event::SessionError {
            session_id: self.session_id.clone(),
            message,
            retryable,
        });
        self.finished = true;
    }
}
