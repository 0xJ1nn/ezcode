//! Streaming adapter for the OpenAI Responses API (`/responses`).

use std::collections::{BTreeMap, VecDeque};
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::provider::{Provider, Request};
pub use crate::responses_request::responses_body;
use crate::sse::{SseEvent, SseParser, is_retryable_status, status_error};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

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
        let client = reqwest::Client::builder().connect_timeout(CONNECT_TIMEOUT).build()?;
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
        builder
    }

    async fn run(&self, request: Request, sender: mpsc::Sender<Event>) {
        let mut decoder = ResponsesDecoder::new(&self.provider, &request.session_id, &request.message_id);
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

impl Provider for OpenAiResponses {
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

async fn send_all(sender: &mpsc::Sender<Event>, decoder: &mut ResponsesDecoder) -> bool {
    while let Some(event) = decoder.next_event() {
        if sender.send(event).await.is_err() {
            return false;
        }
    }
    true
}

#[derive(Default)]
struct PendingCall {
    call_id: String,
    name: String,
    arguments: String,
}

/// Decodes OpenAI Responses SSE events into `ez-protocol` events.
pub struct ResponsesDecoder {
    provider: String,
    session_id: String,
    message_id: String,
    parser: SseParser,
    calls: BTreeMap<String, PendingCall>,
    usage: TokenUsage,
    truncated: bool,
    queue: VecDeque<Event>,
    pub(crate) finished: bool,
}

impl ResponsesDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            session_id: session_id.into(),
            message_id: message_id.into(),
            parser: SseParser::new(),
            calls: BTreeMap::new(),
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

    /// Ends the stream after EOF, failing if no terminal response event arrived.
    pub fn finish(&mut self) {
        if let Some(event) = self.parser.flush()
            && !self.finished
        {
            self.handle_event(event);
        }
        if !self.finished {
            self.fail(
                format!("{} ended the stream before response.completed", self.provider),
                true,
            );
        }
    }

    /// Pops the next emitted session event.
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
            "response.output_text.delta" => {
                if let Some(text) = value.get("delta").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.queue.push_back(Event::MessageDelta {
                        session_id: self.session_id.clone(),
                        message_id: self.message_id.clone(),
                        text: text.to_owned(),
                    });
                }
            }
            "response.reasoning_summary_text.delta" => {
                if let Some(text) = value.get("delta").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.queue.push_back(Event::ThinkingDelta {
                        session_id: self.session_id.clone(),
                        message_id: self.message_id.clone(),
                        text: text.to_owned(),
                    });
                }
            }
            "response.output_item.added" => self.item_added(&value),
            "response.function_call_arguments.delta" => self.call_delta(&value),
            "response.completed" => {
                self.read_response_usage(&value);
                self.complete();
            }
            "response.incomplete" => {
                self.truncated = true;
                self.read_response_usage(&value);
                self.complete();
            }
            "response.failed" => {
                let msg = value
                    .get("response")
                    .and_then(|r| r.get("error"))
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("response failed");
                self.fail(format!("{} failed during the reply: {msg}", self.provider), true);
            }
            _ => {}
        }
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
            .or_else(|| item.get("call_id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let entry = self.calls.entry(key).or_default();
        if let Some(id) = item.get("call_id").and_then(Value::as_str) {
            entry.call_id = id.to_owned();
        }
        if let Some(name) = item.get("name").and_then(Value::as_str) {
            entry.name = name.to_owned();
        }
    }

    fn call_delta(&mut self, value: &Value) {
        let key = value.get("item_id").and_then(Value::as_str).unwrap_or_default();
        if let Some(delta) = value.get("delta").and_then(Value::as_str) {
            self.calls.entry(key.to_owned()).or_default().arguments.push_str(delta);
        }
    }

    fn read_response_usage(&mut self, value: &Value) {
        let Some(usage) = value.get("response").and_then(|r| r.get("usage")) else {
            return;
        };
        let get = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
        let cached = usage
            .get("input_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        self.usage = TokenUsage {
            input_tokens: get("input_tokens").saturating_sub(cached),
            output_tokens: get("output_tokens"),
            cache_read_tokens: cached,
        };
    }

    fn complete(&mut self) {
        let mut calls = std::mem::take(&mut self.calls);
        if self.truncated {
            calls.clear();
        }
        for (idx, (_, call)) in calls.into_iter().enumerate() {
            if call.name.is_empty() {
                self.fail(format!("{} sent a tool call without a name", self.provider), false);
                return;
            }
            let input = match call.arguments.trim() {
                "" => Value::Object(Default::default()),
                raw => match serde_json::from_str::<Value>(raw) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        self.fail(
                            format!("{} sent bad arguments for {}: {error}", self.provider, call.name),
                            false,
                        );
                        return;
                    }
                },
            };
            let call_id = if call.call_id.is_empty() {
                format!("call-{}-{idx}", self.message_id)
            } else {
                call.call_id
            };
            self.queue.push_back(Event::ToolCall {
                session_id: self.session_id.clone(),
                call_id,
                name: call.name,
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
