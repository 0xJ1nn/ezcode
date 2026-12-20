//! AWS Bedrock Converse Stream adapter supporting Bedrock bearer tokens and event frames.

use std::collections::{BTreeMap, VecDeque};
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use ez_protocol::{Event, TokenUsage, ToolResult};
use futures_core::Stream;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::provider::{Message, Provider, Request};
use crate::sse::{is_retryable_status, status_error};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// AWS Bedrock Converse Stream provider using `AWS_BEARER_TOKEN_BEDROCK` authentication.
#[derive(Clone)]
pub struct BedrockConverse {
    region: String,
    base_url: Option<String>,
    bearer_token: String,
    client: reqwest::Client,
}

impl BedrockConverse {
    /// Creates a provider for the given AWS region and Bedrock API bearer token.
    pub fn new(region: impl Into<String>, bearer_token: impl Into<String>) -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder().connect_timeout(CONNECT_TIMEOUT).build()?;
        Ok(Self {
            region: region.into(),
            base_url: None,
            bearer_token: bearer_token.into(),
            client,
        })
    }

    /// Overrides the endpoint base URL (useful for VPC endpoints or local mock servers).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    fn endpoint(&self, model_id: &str) -> String {
        let base = self
            .base_url
            .clone()
            .unwrap_or_else(|| format!("https://bedrock-runtime.{}.amazonaws.com", self.region));
        format!("{}/model/{model_id}/converse-stream", base.trim_end_matches('/'))
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        self.client
            .post(self.endpoint(&request.model.id))
            .bearer_auth(&self.bearer_token)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(bedrock_body(request).to_string())
    }

    async fn run(&self, request: Request, sender: mpsc::Sender<Event>) {
        let mut decoder = BedrockDecoder::new(&request.session_id, &request.message_id);
        let response = match self.build_request(&request).send().await {
            Ok(response) => response,
            Err(error) => {
                decoder.fail(format!("bedrock could not be read: {error}"), true);
                send_all(&sender, &mut decoder).await;
                return;
            }
        };
        decoder.status(response.status().as_u16());
        let mut body = std::pin::pin!(response.bytes_stream());
        loop {
            if !decoder.finished {
                match poll_fn(|cx| body.as_mut().poll_next(cx)).await {
                    Some(Ok(bytes)) => decoder.push_event_stream(&bytes),
                    Some(Err(error)) => {
                        decoder.fail(format!("bedrock could not be read: {error}"), true);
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

impl Provider for BedrockConverse {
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

async fn send_all(sender: &mpsc::Sender<Event>, decoder: &mut BedrockDecoder) -> bool {
    while let Some(event) = decoder.next_event() {
        if sender.send(event).await.is_err() {
            return false;
        }
    }
    true
}

/// Builds a Bedrock Converse JSON request body.
pub fn bedrock_body(request: &Request) -> Value {
    let mut system = Vec::new();
    let mut messages = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system.push(json!({ "text": text })),
            Message::User { text } => messages.push(json!({
                "role": "user",
                "content": [{ "text": text }],
            })),
            Message::Model { text, calls } => {
                let mut content = Vec::new();
                if !text.is_empty() {
                    content.push(json!({ "text": text }));
                }
                for call in calls {
                    content.push(json!({
                        "toolUse": {
                            "toolUseId": call.call_id,
                            "name": call.name,
                            "input": call.input,
                        }
                    }));
                }
                messages.push(json!({ "role": "assistant", "content": content }));
            }
            Message::Tool { call_id, result } => {
                let (text, status) = match result {
                    ToolResult::Ok { output } => match output {
                        Value::String(s) => (s.clone(), "success"),
                        other => (other.to_string(), "success"),
                    },
                    ToolResult::Error { message } => (message.clone(), "error"),
                };
                messages.push(json!({
                    "role": "user",
                    "content": [{
                        "toolResult": {
                            "toolUseId": call_id,
                            "content": [{ "text": text }],
                            "status": status,
                        }
                    }],
                }));
            }
        }
    }
    let mut body = json!({ "messages": messages });
    if !system.is_empty() {
        body["system"] = Value::Array(system);
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|spec| {
                json!({
                    "toolSpec": {
                        "name": spec.name,
                        "description": spec.description,
                        "inputSchema": { "json": spec.input_schema },
                    }
                })
            })
            .collect();
        body["toolConfig"] = json!({ "tools": tools });
    }
    body
}

#[derive(Default)]
struct PendingTool {
    id: String,
    name: String,
    input: String,
}

/// Decodes AWS binary event-stream messages or plain JSON Converse events.
pub struct BedrockDecoder {
    session_id: String,
    message_id: String,
    buffer: Vec<u8>,
    tools: BTreeMap<u64, PendingTool>,
    usage: TokenUsage,
    truncated: bool,
    queue: VecDeque<Event>,
    pub(crate) finished: bool,
}

impl BedrockDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            message_id: message_id.into(),
            buffer: Vec::new(),
            tools: BTreeMap::new(),
            usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
            },
            truncated: false,
            queue: VecDeque::new(),
            finished: false,
        }
    }

    /// Records the HTTP status code and ends the turn on non-2xx responses.
    pub fn status(&mut self, status: u16) {
        if !(200..300).contains(&status) {
            self.fail(status_error("bedrock", status), is_retryable_status(status));
        }
    }

    /// Feeds bytes from the AWS EventStream binary framing.
    pub fn push_event_stream(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
        while !self.finished && self.buffer.len() >= 16 {
            let total_len =
                u32::from_be_bytes([self.buffer[0], self.buffer[1], self.buffer[2], self.buffer[3]]) as usize;
            let headers_len =
                u32::from_be_bytes([self.buffer[4], self.buffer[5], self.buffer[6], self.buffer[7]]) as usize;
            if total_len < 16 || headers_len > total_len.saturating_sub(16) {
                self.fail("bedrock sent a malformed event-stream frame".to_owned(), true);
                return;
            }
            if self.buffer.len() < total_len {
                return;
            }
            let frame: Vec<u8> = self.buffer.drain(..total_len).collect();
            let payload_start = 12 + headers_len;
            let payload_end = total_len - 4;
            if payload_start <= payload_end {
                let payload = &frame[payload_start..payload_end];
                if let Ok(text) = std::str::from_utf8(payload)
                    && let Ok(value) = serde_json::from_str::<Value>(text)
                {
                    self.push_json_event(&value);
                }
            }
        }
    }

    /// Processes a single decoded Converse Stream JSON event object.
    pub fn push_json_event(&mut self, value: &Value) {
        if let Some(start) = value.get("contentBlockStart").and_then(|s| s.get("start"))
            && let Some(tool) = start.get("toolUse")
        {
            let idx = value
                .get("contentBlockStart")
                .and_then(|s| s.get("contentBlockIndex"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let entry = self.tools.entry(idx).or_default();
            entry.id = tool
                .get("toolUseId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            entry.name = tool.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        }
        if let Some(delta_wrap) = value.get("contentBlockDelta")
            && let Some(delta) = delta_wrap.get("delta")
        {
            let idx = delta_wrap.get("contentBlockIndex").and_then(Value::as_u64).unwrap_or(0);
            if let Some(text) = delta.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                self.queue.push_back(Event::MessageDelta {
                    session_id: self.session_id.clone(),
                    message_id: self.message_id.clone(),
                    text: text.to_owned(),
                });
            }
            if let Some(tool_input) = delta
                .get("toolUse")
                .and_then(|t| t.get("input"))
                .and_then(Value::as_str)
            {
                self.tools.entry(idx).or_default().input.push_str(tool_input);
            }
        }
        if let Some(stop) = value
            .get("messageStop")
            .and_then(|s| s.get("stopReason"))
            .and_then(Value::as_str)
        {
            self.truncated |= stop == "max_tokens";
        }
        if let Some(usage) = value.get("metadata").and_then(|m| m.get("usage")) {
            let get = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            self.usage = TokenUsage {
                input_tokens: get("inputTokens"),
                output_tokens: get("outputTokens"),
                cache_read_tokens: get("cacheReadInputTokens"),
            };
            self.complete();
        }
    }

    /// Finalizes the stream after EOF.
    pub fn finish(&mut self) {
        if !self.finished {
            self.complete();
        }
    }

    /// Pops the next ready event.
    pub fn next_event(&mut self) -> Option<Event> {
        self.queue.pop_front()
    }

    fn complete(&mut self) {
        let mut tools = std::mem::take(&mut self.tools);
        if self.truncated {
            tools.clear();
        }
        for (idx, tool) in tools {
            if tool.name.is_empty() {
                self.fail("bedrock sent a tool call without a name".to_owned(), false);
                return;
            }
            let input = match tool.input.trim() {
                "" => Value::Object(Default::default()),
                raw => serde_json::from_str::<Value>(raw).unwrap_or_else(|_| Value::Object(Default::default())),
            };
            let call_id = if tool.id.is_empty() {
                format!("call-{}-{idx}", self.message_id)
            } else {
                tool.id
            };
            self.queue.push_back(Event::ToolCall {
                session_id: self.session_id.clone(),
                call_id,
                name: tool.name,
                input,
            });
        }
        self.queue.push_back(Event::MessageDone {
            session_id: self.session_id.clone(),
            message_id: self.message_id.clone(),
            usage: self.usage,
            truncated: self.truncated,
        });
        self.finished = true;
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
