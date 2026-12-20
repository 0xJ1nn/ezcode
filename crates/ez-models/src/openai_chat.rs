//! Streaming for every provider that speaks the OpenAI Chat Completions format.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use std::collections::{BTreeMap, VecDeque};
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::chat_request::request_body;
use crate::provider::{Provider, Request};

/// An OpenAI Chat Completions provider, pointed at the base URL the caller names.
#[derive(Clone)]
pub struct OpenAiChat {
    provider: String,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
}

impl OpenAiChat {
    /// Starts a provider for `base_url` (the part before `/chat/completions`) and its key.
    ///
    /// Fails only when the HTTP client cannot be built, which means TLS is unavailable.
    pub fn new(
        provider: impl Into<String>,
        base_url: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Result<Self, reqwest::Error> {
        Ok(Self {
            provider: provider.into(),
            base_url: base_url.into(),
            api_key: api_key.into(),
            client: reqwest::Client::builder().build()?,
        })
    }

    /// Sends the request and forwards the events its reply produces until the turn ends.
    async fn run(&self, request: Request, sender: mpsc::Sender<Event>) {
        let mut decoder = ChatDecoder::new(&self.provider, &request.session_id, &request.message_id);
        let response = self
            .client
            .post(format!("{}/chat/completions", self.base_url.trim_end_matches('/')))
            .bearer_auth(&self.api_key)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(request_body(&request).to_string())
            .send()
            .await;
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                decoder.fail(format!("{} could not be read: {error}", self.provider), true);
                send_ready(&sender, &mut decoder).await;
                return;
            }
        };
        decoder.status(response.status().as_u16());
        let mut body = std::pin::pin!(response.bytes_stream());
        loop {
            if !decoder.finished {
                match poll_fn(|context| body.as_mut().poll_next(context)).await {
                    Some(Ok(bytes)) => decoder.push(&bytes),
                    Some(Err(error)) => decoder.fail(format!("{} could not be read: {error}", self.provider), true),
                    None => decoder.finish(),
                }
            }
            if !send_ready(&sender, &mut decoder).await || decoder.finished {
                return;
            }
        }
    }
}

impl Provider for OpenAiChat {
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

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Event>> {
        self.get_mut().receiver.poll_recv(context)
    }
}

async fn send_ready(sender: &mpsc::Sender<Event>, decoder: &mut ChatDecoder) -> bool {
    while let Some(event) = decoder.next_event() {
        if sender.send(event).await.is_err() {
            return false;
        }
    }
    true
}

/// Decodes one Chat Completions reply's server-sent events into the events of its turn.
pub struct ChatDecoder {
    provider: String,
    session_id: String,
    message_id: String,
    buffer: Vec<u8>,
    data: String,
    calls: BTreeMap<u64, PendingCall>,
    usage: TokenUsage,
    truncated: bool,
    queue: VecDeque<Event>,
    finished: bool,
}

#[derive(Default)]
struct PendingCall {
    id: String,
    name: String,
    arguments: String,
}

impl ChatDecoder {
    /// Starts decoding the reply to one message of a session.
    pub fn new(provider: impl Into<String>, session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            session_id: session_id.into(),
            message_id: message_id.into(),
            buffer: Vec::new(),
            data: String::new(),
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

    /// Records the HTTP status: a failed one ends the turn with a `session.error`.
    pub fn status(&mut self, status: u16) {
        if (200..300).contains(&status) {
            return;
        }
        let message = match status {
            401 | 403 => format!("the {} key was refused (HTTP {status}); check the key", self.provider),
            429 => format!("{} is rate limiting requests (HTTP 429)", self.provider),
            _ => format!("{} failed or refused the request (HTTP {status})", self.provider),
        };
        self.fail(message, is_retryable(status.into()));
    }

    /// Feeds the next piece of the response body.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
        while !self.finished
            && let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n')
        {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            let line = &line[..line.len() - 1];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let text = String::from_utf8_lossy(line);
            self.line(text.as_ref());
        }
    }

    /// Ends the body: a stream that never sent `[DONE]` is reported as retryable.
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        if !self.data.is_empty() {
            let data = std::mem::take(&mut self.data);
            self.event(&data);
        }
        if self.finished {
            return;
        }
        self.fail(format!("{} ended the stream before [DONE]", self.provider), true);
    }

    /// Takes the next event the body has produced.
    pub fn next_event(&mut self) -> Option<Event> {
        self.queue.pop_front()
    }

    fn line(&mut self, line: &str) {
        if line.is_empty() {
            if !self.data.is_empty() {
                let data = std::mem::take(&mut self.data);
                self.event(&data);
            }
            return;
        }
        let Some(value) = line.strip_prefix("data:") else {
            return;
        };
        let value = value.strip_prefix(' ').unwrap_or(value);
        if !self.data.is_empty() {
            self.data.push('\n');
        }
        self.data.push_str(value);
    }

    /// Reads one event's data: a JSON chunk of the reply, or the `[DONE]` marker.
    fn event(&mut self, data: &str) {
        let data = data.trim();
        if data.is_empty() {
            return;
        }
        if data == "[DONE]" {
            self.complete();
            return;
        }
        match serde_json::from_str::<Value>(data) {
            Ok(chunk) => self.chunk(&chunk),
            Err(error) => self.fail(
                format!("{} sent a stream chunk that is not JSON: {error}", self.provider),
                true,
            ),
        }
    }

    fn chunk(&mut self, chunk: &Value) {
        if let Some(usage) = chunk.get("usage").filter(|usage| usage.is_object()) {
            self.usage = read_usage(usage);
        }
        let choice = chunk
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first());
        let finish_reason = choice
            .and_then(|choice| choice.get("finish_reason"))
            .and_then(Value::as_str);
        let error = chunk.get("error").filter(|error| !error.is_null());
        if error.is_some() || finish_reason == Some("error") {
            self.fail_mid_reply(error.unwrap_or(&Value::Null));
            return;
        }
        self.truncated |= finish_reason == Some("length");
        let Some(delta) = choice.and_then(|choice| choice.get("delta")) else {
            return;
        };
        if let Some(text) = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            self.queue.push_back(Event::MessageDelta {
                session_id: self.session_id.clone(),
                message_id: self.message_id.clone(),
                text: text.to_owned(),
            });
        }
        let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) else {
            return;
        };
        for (position, call) in calls.iter().enumerate() {
            let index = call.get("index").and_then(Value::as_u64).unwrap_or(position as u64);
            let pending = self.calls.entry(index).or_default();
            if let Some(id) = call.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()) {
                pending.id = id.to_owned();
            }
            let Some(function) = call.get("function") else {
                continue;
            };
            let name = function.get("name").and_then(Value::as_str);
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                pending.name = name.to_owned();
            }
            if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                pending.arguments.push_str(arguments);
            }
        }
    }

    /// Ends a reply that sent `[DONE]`: its tool calls, then what the reply cost.
    fn complete(&mut self) {
        if self.finished {
            return;
        }
        let mut calls = std::mem::take(&mut self.calls);
        if self.truncated {
            // A call cut short can still read as a complete one, so none of them is safe to run.
            calls.clear();
        }
        let mut events = Vec::with_capacity(calls.len() + 1);
        for (index, call) in calls {
            if call.name.is_empty() {
                self.fail(format!("{} sent a tool call without a name", self.provider), false);
                return;
            }
            let input = match call.arguments.trim() {
                "" => Value::Object(Default::default()),
                arguments => match serde_json::from_str::<Value>(arguments) {
                    Ok(input) => input,
                    Err(error) => {
                        self.fail(
                            format!("{} sent bad arguments for {}: {error}", self.provider, call.name),
                            false,
                        );
                        return;
                    }
                },
            };
            let call_id = if call.id.is_empty() {
                format!("call-{}-{index}", self.message_id)
            } else {
                call.id
            };
            events.push(Event::ToolCall {
                session_id: self.session_id.clone(),
                call_id,
                name: call.name,
                input,
            });
        }
        events.push(Event::MessageDone {
            session_id: self.session_id.clone(),
            message_id: self.message_id.clone(),
            usage: self.usage,
            truncated: self.truncated,
        });
        self.queue.extend(events);
        self.finished = true;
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
        self.fail(
            format!("{} failed during the reply: {reason}", self.provider),
            status.is_none_or(is_retryable),
        );
    }

    /// Ends the turn with the error the reader acts on; the first ending wins.
    fn fail(&mut self, message: String, retryable: bool) {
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

/// Whether a request that failed with this HTTP status may work when sent again.
fn is_retryable(status: u64) -> bool {
    matches!(status, 429 | 500..=599)
}

fn read_usage(usage: &Value) -> TokenUsage {
    let count = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    // OpenAI, DeepSeek and Kimi place cache reads in different fields; the first present wins.
    let cache_read = usage
        .get("prompt_tokens_details")
        .and_then(|details| details.get("cached_tokens"))
        .or_else(|| usage.get("prompt_cache_hit_tokens"))
        .or_else(|| usage.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    TokenUsage {
        // The cached part is reported apart, as pi reports it, so a turn is not counted twice.
        input_tokens: count("prompt_tokens").saturating_sub(cache_read),
        output_tokens: count("completion_tokens"),
        cache_read_tokens: cache_read,
    }
}
