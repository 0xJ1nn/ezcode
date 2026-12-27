//! Streaming for every provider that speaks the OpenAI Chat Completions format.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use ez_protocol::Event;
use futures_core::Stream;

pub use crate::chat_decoder::ChatDecoder;
use crate::chat_request::request_body;
use crate::compat::{Compat, ThinkingFormat};
use crate::http;
use crate::provider::{Provider, Request};
use crate::reply_stream::reply_stream;

/// An OpenAI Chat Completions provider, pointed at the base URL the caller names.
#[derive(Clone)]
pub struct OpenAiChat {
    provider: String,
    base_url: String,
    api_key: String,
    compat: Compat,
    client: reqwest::Client,
}

/// Builds the Chat Completions request body for `request` with `compat`.
pub fn chat_body(request: &Request, compat: &Compat) -> serde_json::Value {
    request_body(request, compat)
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
        let client = http::client()?;
        let provider = provider.into();
        let base_url = base_url.into();
        let compat = Compat::for_chat(&provider, &base_url);
        Ok(Self {
            provider,
            base_url,
            api_key: api_key.into(),
            compat,
            client,
        })
    }

    /// Leaves out `stream_options.include_usage` for servers that reject it.
    pub fn without_stream_usage(mut self) -> Self {
        self.compat.include_stream_usage = false;
        self
    }

    fn build_request(&self, request: &Request) -> reqwest::RequestBuilder {
        self.build_request_as(request, &self.compat, false)
    }

    fn build_plain_request(&self, request: &Request) -> reqwest::RequestBuilder {
        let plain = Compat {
            include_stream_usage: false,
            reasoning_effort: false,
            thinking: ThinkingFormat::Omit,
            ..self.compat.clone()
        };
        self.build_request_as(request, &plain, true)
    }

    fn build_request_as(&self, request: &Request, compat: &Compat, plain: bool) -> reqwest::RequestBuilder {
        let mut body = request_body(request, compat);
        if plain && let Some(tools) = body.get_mut("tools") {
            crate::chat_request::strip_schema_annotations(tools);
        }
        let mut builder = self
            .client
            .post(format!("{}/chat/completions", self.base_url.trim_end_matches('/')))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .body(body.to_string());
        if !self.api_key.trim().is_empty() {
            builder = builder.bearer_auth(&self.api_key);
        }
        crate::identity::apply(builder, &self.provider, &self.base_url, &request.session_id)
    }
}

impl Provider for OpenAiChat {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let decoder = ChatDecoder::new(&self.provider, &request.session_id, &request.message_id);
        reply_stream(
            &self.provider,
            &self.api_key,
            &request.model,
            self.build_request(&request),
            Some(self.build_plain_request(&request)),
            &self.base_url,
            decoder,
        )
    }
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
            effort: crate::effort::Effort::Medium,
            limits: crate::provider::Limits::default(),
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
