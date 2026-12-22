//! Streaming for every provider that speaks the OpenAI Chat Completions format.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use ez_protocol::Event;
use futures_core::Stream;
use tokio::sync::mpsc;

pub use crate::chat_decoder::ChatDecoder;
use crate::chat_request::{StreamUsage, request_body};
use crate::provider::{Provider, Request};
use crate::refusal::refusal;

/// How long opening the connection to a provider may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// An OpenAI Chat Completions provider, pointed at the base URL the caller names.
#[derive(Clone)]
pub struct OpenAiChat {
    provider: String,
    base_url: String,
    api_key: String,
    stream_usage: StreamUsage,
    client: reqwest::Client,
}

impl OpenAiChat {
    /// Starts a provider for `base_url` (the part before `/chat/completions`) and its key.
    /// An empty key omits the `Authorization` header for local servers.
    ///
    /// Fails only when the HTTP client cannot be built, which means TLS is unavailable.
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
            stream_usage: StreamUsage::Include,
            client,
        })
    }

    /// Leaves out `stream_options.include_usage` for servers that reject it.
    pub fn without_stream_usage(mut self) -> Self {
        self.stream_usage = StreamUsage::Omit;
        self
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        let mut builder = self
            .client
            .post(format!("{}/chat/completions", self.base_url.trim_end_matches('/')))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(request_body(request, self.stream_usage).to_string());
        if !self.api_key.trim().is_empty() {
            builder = builder.bearer_auth(&self.api_key);
        }
        builder
    }

    /// Sends the request and forwards the events its reply produces until the turn ends.
    async fn run(&self, request: Request, sender: mpsc::Sender<Event>) {
        let mut decoder = ChatDecoder::new(&self.provider, &request.session_id, &request.message_id);
        let mut response = match self.build_request(&request).send().await {
            Ok(response) => response,
            Err(error) => {
                decoder.fail(format!("{} could not be read: {error}", self.provider), true);
                send_ready(&sender, &mut decoder).await;
                return;
            }
        };
        if let Some(refusal) = refusal(&self.provider, &self.api_key, &mut response).await {
            decoder.fail(refusal.message, refusal.retryable);
            send_ready(&sender, &mut decoder).await;
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::OpenAiChat;
    use crate::provider::{Message, Request};
    use ez_protocol::ModelId;

    fn sample_request() -> Request {
        Request {
            session_id: "s-1".to_owned(),
            message_id: "m-1".to_owned(),
            model: ModelId {
                provider: "ollama".to_owned(),
                id: "qwen2.5-coder:14b".to_owned(),
            },
            messages: vec![Message::User {
                text: "hello".to_owned(),
            }],
            tools: Vec::new(),
        }
    }

    #[test]
    fn empty_api_key_omits_authorization_header() {
        let provider = OpenAiChat::new("ollama", "http://localhost:11434/v1", "  ");
        assert!(provider.is_ok());
        let built = provider
            .ok()
            .and_then(|p| p.build_request(&sample_request()).build().ok());
        assert!(
            built
                .as_ref()
                .is_some_and(|r| !r.headers().contains_key("authorization"))
        );
    }

    #[test]
    fn non_empty_api_key_sends_bearer_authorization() {
        let provider = OpenAiChat::new("openai", "https://api.openai.com/v1", "test-key");
        assert!(provider.is_ok());
        let built = provider
            .ok()
            .and_then(|p| p.build_request(&sample_request()).build().ok());
        assert_eq!(
            built
                .as_ref()
                .and_then(|r| r.headers().get("authorization"))
                .and_then(|v| v.to_str().ok()),
            Some("Bearer test-key")
        );
    }
}
