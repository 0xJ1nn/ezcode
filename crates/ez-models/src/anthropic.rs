//! Streaming adapter for the Anthropic Messages API with prompt caching breakpoints.

use std::collections::{BTreeMap, VecDeque};
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;
use tokio::sync::mpsc;

pub use crate::anthropic_request::anthropic_body;
use crate::provider::{Provider, Request};
use crate::sse::{SseEvent, SseParser, is_retryable_status, status_error};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_TOKENS: u64 = 8_192;
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Anthropic Messages API provider supporting prompt caching and extended thinking streams.
#[derive(Clone)]
pub struct AnthropicMessages {
    provider: String,
    base_url: String,
    api_key: String,
    max_tokens: u64,
    client: reqwest::Client,
}

impl AnthropicMessages {
    /// Creates a provider targeting `base_url` (before `/v1/messages`) with an API key.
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
            max_tokens: DEFAULT_MAX_TOKENS,
            client,
        })
    }

    /// Sets the `max_tokens` limit sent with every Messages request.
    pub fn with_max_tokens(mut self, max_tokens: u64) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        let base = self.base_url.trim_end_matches('/');
        let root = base.strip_suffix("/v1").unwrap_or(base);
        self.client
            .post(format!("{root}/v1/messages"))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(anthropic_body(request, self.max_tokens).to_string())
    }

    async fn run(&self, request: Request, sender: mpsc::Sender<Event>) {
        let mut decoder = AnthropicDecoder::new(&self.provider, &request.session_id, &request.message_id);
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

impl Provider for AnthropicMessages {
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

async fn send_all(sender: &mpsc::Sender<Event>, decoder: &mut AnthropicDecoder) -> bool {
    while let Some(event) = decoder.next_event() {
        if sender.send(event).await.is_err() {
            return false;
        }
    }
    true
}

#[derive(Default)]
struct PendingTool {
    id: String,
    name: String,
    arguments: String,
}

/// Decodes Anthropic Messages SSE events into `ez-protocol` events.
pub struct AnthropicDecoder {
    provider: String,
    session_id: String,
    message_id: String,
    parser: SseParser,
    tools: BTreeMap<u64, PendingTool>,
    usage: TokenUsage,
    truncated: bool,
    queue: VecDeque<Event>,
    pub(crate) finished: bool,
}

impl AnthropicDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            session_id: session_id.into(),
            message_id: message_id.into(),
            parser: SseParser::new(),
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

    /// Records the HTTP status code and ends the stream on non-2xx responses.
    pub fn status(&mut self, status: u16) {
        if !(200..300).contains(&status) {
            self.fail(status_error(&self.provider, status), is_retryable_status(status));
        }
    }

    /// Feeds the next body chunk into the SSE decoder.
    pub fn push(&mut self, bytes: &[u8]) {
        for event in self.parser.push(bytes) {
            if self.finished {
                return;
            }
            self.handle_event(event);
        }
    }

    /// Marks end of body, reporting an error if `message_stop` was never received.
    pub fn finish(&mut self) {
        if let Some(event) = self.parser.flush()
            && !self.finished
        {
            self.handle_event(event);
        }
        if !self.finished {
            self.fail(format!("{} ended the stream before message_stop", self.provider), true);
        }
    }

    /// Pops the next emitted session event if ready.
    pub fn next_event(&mut self) -> Option<Event> {
        self.queue.pop_front()
    }

    fn handle_event(&mut self, sse: SseEvent) {
        let Ok(value) = serde_json::from_str::<Value>(&sse.data) else {
            self.fail(format!("{} sent non-JSON stream data", self.provider), true);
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
                let stop = value
                    .get("delta")
                    .and_then(|d| d.get("stop_reason"))
                    .and_then(Value::as_str);
                self.truncated |= stop == Some("max_tokens");
            }
            "message_stop" => self.complete(),
            "error" => {
                let msg = value
                    .get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown stream error");
                self.fail(format!("{} failed during the reply: {msg}", self.provider), true);
            }
            _ => {}
        }
    }

    fn start_block(&mut self, value: &Value) {
        let index = value.get("index").and_then(Value::as_u64).unwrap_or(0);
        let Some(block) = value.get("content_block") else {
            return;
        };
        if block.get("type").and_then(Value::as_str) == Some("tool_use") {
            let pending = self.tools.entry(index).or_default();
            if let Some(id) = block.get("id").and_then(Value::as_str) {
                pending.id = id.to_owned();
            }
            if let Some(name) = block.get("name").and_then(Value::as_str) {
                pending.name = name.to_owned();
            }
        }
    }

    fn delta_block(&mut self, value: &Value) {
        let index = value.get("index").and_then(Value::as_u64).unwrap_or(0);
        let Some(delta) = value.get("delta") else {
            return;
        };
        match delta.get("type").and_then(Value::as_str) {
            Some("text_delta") => {
                if let Some(text) = delta.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.queue.push_back(Event::MessageDelta {
                        session_id: self.session_id.clone(),
                        message_id: self.message_id.clone(),
                        text: text.to_owned(),
                    });
                }
            }
            Some("thinking_delta") => {
                if let Some(text) = delta.get("thinking").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.queue.push_back(Event::ThinkingDelta {
                        session_id: self.session_id.clone(),
                        message_id: self.message_id.clone(),
                        text: text.to_owned(),
                    });
                }
            }
            Some("input_json_delta") => {
                if let Some(part) = delta.get("partial_json").and_then(Value::as_str) {
                    self.tools.entry(index).or_default().arguments.push_str(part);
                }
            }
            _ => {}
        }
    }

    fn merge_usage(&mut self, usage: &Value) {
        let get = |key: &str| usage.get(key).and_then(Value::as_u64);
        if let Some(v) = get("input_tokens") {
            self.usage.input_tokens = v;
        }
        if let Some(v) = get("output_tokens") {
            self.usage.output_tokens = v;
        }
        if let Some(v) = get("cache_read_input_tokens") {
            self.usage.cache_read_tokens = v;
        }
    }

    fn complete(&mut self) {
        let mut tools = std::mem::take(&mut self.tools);
        if self.truncated {
            tools.clear();
        }
        for (index, tool) in tools {
            if tool.name.is_empty() {
                self.fail(format!("{} sent a tool call without a name", self.provider), false);
                return;
            }
            let input = match tool.arguments.trim() {
                "" => Value::Object(Default::default()),
                raw => match serde_json::from_str::<Value>(raw) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        self.fail(
                            format!("{} sent bad arguments for {}: {error}", self.provider, tool.name),
                            false,
                        );
                        return;
                    }
                },
            };
            let call_id = if tool.id.is_empty() {
                format!("call-{}-{index}", self.message_id)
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
