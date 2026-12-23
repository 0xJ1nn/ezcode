//! Mistral Chat adapter normalizing tool call identifiers to 9 alphanumeric characters.

use ez_protocol::Event;
use futures_core::Stream;

use crate::openai_chat::OpenAiChat;
use crate::provider::{Message, Provider, Request};

/// Mistral API provider backed by the OpenAI-compatible Chat Completions endpoint.
#[derive(Clone)]
pub struct MistralChat {
    inner: OpenAiChat,
}

impl MistralChat {
    /// Creates a Mistral provider targeting `base_url` (usually `https://api.mistral.ai/v1`).
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>) -> Result<Self, reqwest::Error> {
        let inner = OpenAiChat::new("mistral", base_url, api_key)?.without_stream_usage();
        Ok(Self { inner })
    }
}

impl Provider for MistralChat {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        self.inner.stream(normalize_request(request))
    }
}

/// Rewrites every tool call id in `request` to Mistral's 9-character alphanumeric requirement.
pub fn normalize_request(mut request: Request) -> Request {
    for message in &mut request.messages {
        match message {
            Message::Model { calls, .. } => {
                for call in calls {
                    call.call_id = normalize_tool_id(&call.call_id);
                }
            }
            Message::Tool { call_id, .. } => {
                *call_id = normalize_tool_id(call_id);
            }
            Message::System { .. } | Message::User { .. } | Message::Image(_) => {}
        }
    }
    request
}

/// Deterministically maps any identifier to exactly 9 ASCII alphanumeric characters.
pub fn normalize_tool_id(id: &str) -> String {
    let clean: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
    if clean.len() == 9 {
        return clean;
    }
    const ALPHANUM: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let mut out = String::with_capacity(9);
    for _ in 0..9 {
        let idx = (hash as usize) % ALPHANUM.len();
        out.push(ALPHANUM[idx] as char);
        hash = hash.rotate_right(7).wrapping_add(0x9e37_79b9_7f4a_7c15);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::normalize_tool_id;

    #[test]
    fn normalizes_tool_ids_to_nine_alphanumeric_chars() {
        let mapped = normalize_tool_id("call_abc-12345");
        assert_eq!(mapped.len(), 9);
        assert!(mapped.chars().all(|ch| ch.is_ascii_alphanumeric()));
        assert_eq!(mapped, normalize_tool_id("call_abc-12345"));
        assert_eq!(normalize_tool_id("AbCd12345"), "AbCd12345");
    }
}
