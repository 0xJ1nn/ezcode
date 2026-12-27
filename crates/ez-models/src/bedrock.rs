//! AWS Bedrock Converse Stream adapter supporting Bedrock bearer tokens and event frames.

use std::collections::BTreeMap;

use ez_protocol::{Event, TokenUsage};
use futures_core::Stream;
use serde_json::{Value, json};

pub use crate::bedrock_request::bedrock_body;
use crate::call_input::call_input;
use crate::http;
use crate::provider::{Provider, Request};
use crate::reply::{PendingCall, ReplyDecoder, ReplyEvents};
use crate::reply_stream::reply_stream;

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
        let client = http::client()?;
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
        let builder = self
            .client
            .post(self.endpoint(&request.model.id))
            .bearer_auth(&self.bearer_token)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(bedrock_body(request).to_string());
        crate::identity::apply(
            builder,
            "bedrock",
            self.base_url.as_deref().unwrap_or(""),
            &request.session_id,
        )
    }
}

impl Provider for BedrockConverse {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let decoder = BedrockDecoder::new(&request.session_id, &request.message_id);
        reply_stream(
            "bedrock",
            &self.bearer_token,
            &request.model,
            self.build_request(&request),
            None,
            self.base_url.as_deref().unwrap_or(""),
            decoder,
        )
    }
}

/// Decodes AWS binary event-stream messages or plain JSON Converse events.
pub struct BedrockDecoder {
    buffer: Vec<u8>,
    calls: BTreeMap<u64, PendingCall>,
    /// The text and reasoning blocks as they came, for sending signed reasoning back.
    blocks: BTreeMap<u64, Value>,
    reply: ReplyEvents,
}

impl BedrockDecoder {
    /// Creates a decoder for one turn of `session_id` and `message_id`.
    pub fn new(session_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            buffer: Vec::new(),
            calls: BTreeMap::new(),
            blocks: BTreeMap::new(),
            reply: ReplyEvents::new("bedrock", session_id, message_id),
        }
    }

    /// Reads one frame of the AWS event stream: two lengths and their checksum, headers, payload, checksum.
    fn frame(&mut self, frame: &[u8], headers_len: usize) {
        let headers = &frame[12..12 + headers_len];
        let payload = &frame[12 + headers_len..frame.len() - 4];
        let Ok(value) = serde_json::from_slice::<Value>(payload) else {
            return;
        };
        if let Some(kind) = ERRORS.iter().find(|kind| contains(headers, kind.0.as_bytes())) {
            let reason = value.get("message").and_then(Value::as_str).unwrap_or(kind.0);
            self.reply.fail_mid_reply(reason, kind.1);
            return;
        }
        match EVENTS.iter().find(|kind| contains(headers, kind.as_bytes())) {
            // A frame names its event in the headers and holds only what is inside it.
            Some(kind) if value.get(*kind).is_none() => self.push_json_event(&json!({ *kind: value })),
            _ => self.push_json_event(&value),
        }
    }

    /// Processes a single decoded Converse Stream JSON event object.
    pub fn push_json_event(&mut self, value: &Value) {
        let index = |of: &str| {
            let index = value.get(of).and_then(|event| event.get("contentBlockIndex"));
            index.and_then(Value::as_u64).unwrap_or(0)
        };
        if let Some(tool) = value.pointer("/contentBlockStart/start/toolUse") {
            let text = |key: &str| tool.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
            let call = self.calls.entry(index("contentBlockStart")).or_default();
            call.id = text("toolUseId");
            call.name = text("name");
        }
        if let Some(delta) = value.pointer("/contentBlockDelta/delta") {
            let text = |path: &str| delta.pointer(path).and_then(Value::as_str).unwrap_or_default();
            self.reply.text(text("/text"));
            self.reply.thinking(text("/reasoningContent/text"));
            self.grow(index("contentBlockDelta"), delta);
            if let Some(input) = delta.pointer("/toolUse/input").and_then(Value::as_str) {
                let call = self.calls.entry(index("contentBlockDelta")).or_default();
                call.arguments.push_str(input);
            }
        }
        if let Some(stop) = value.pointer("/messageStop/stopReason").and_then(Value::as_str) {
            self.reply.truncated |= stop == "max_tokens";
        }
        // The last event of a reply.
        if let Some(usage) = value.pointer("/metadata/usage") {
            let get = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            self.reply.usage = TokenUsage {
                input_tokens: get("inputTokens") + get("cacheWriteInputTokens"),
                output_tokens: get("outputTokens"),
                cache_read_tokens: get("cacheReadInputTokens"),
                cache_write_tokens: get("cacheWriteInputTokens"),
            };
            self.complete();
        }
    }

    /// Adds a piece to the block it belongs to.
    fn grow(&mut self, index: u64, delta: &Value) {
        let pieces = [
            ("/text", "/text"),
            ("/reasoningContent/text", "/reasoningContent/reasoningText/text"),
            (
                "/reasoningContent/signature",
                "/reasoningContent/reasoningText/signature",
            ),
            ("/reasoningContent/redactedContent", "/reasoningContent/redactedContent"),
        ];
        for (from, to) in pieces {
            let Some(piece) = delta.pointer(from).and_then(Value::as_str) else {
                continue;
            };
            let mut place = self.blocks.entry(index).or_insert_with(|| json!({}));
            for key in to.split('/').skip(1) {
                place = &mut place[key];
            }
            let whole = format!("{}{piece}", place.as_str().unwrap_or_default());
            *place = Value::String(whole);
        }
    }

    fn complete(&mut self) {
        let mut blocks = std::mem::take(&mut self.blocks);
        let thinks = blocks.values().any(|block| block.get("reasoningContent").is_some());
        for (index, call) in &self.calls {
            let input = call_input(&call.arguments);
            let call = json!({ "toolUseId": call.id, "name": call.name, "input": input });
            blocks.insert(*index, json!({ "toolUse": call }));
        }
        blocks.retain(|_, block| block["text"] != "");
        let kept = thinks.then(|| Value::Array(blocks.into_values().collect()));
        self.reply.complete(std::mem::take(&mut self.calls).into_values(), kept);
    }
}

/// The events a frame can hold.
const EVENTS: [&str; 6] = [
    "messageStart",
    "contentBlockStart",
    "contentBlockDelta",
    "contentBlockStop",
    "messageStop",
    "metadata",
];

/// The errors a frame can hold, and whether asking again may help.
const ERRORS: [(&str, bool); 5] = [
    ("internalServerException", true),
    ("modelStreamErrorException", true),
    ("serviceUnavailableException", true),
    ("throttlingException", true),
    ("validationException", false),
];

fn contains(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|part| part == word)
}

impl ReplyDecoder for BedrockDecoder {
    fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
        while !self.reply.finished() && self.buffer.len() >= 16 {
            let length = |at: usize| {
                let bytes = [
                    self.buffer[at],
                    self.buffer[at + 1],
                    self.buffer[at + 2],
                    self.buffer[at + 3],
                ];
                u32::from_be_bytes(bytes) as usize
            };
            let (total_len, headers_len) = (length(0), length(4));
            if total_len < 16 || headers_len > total_len - 16 {
                self.reply
                    .fail("bedrock sent a malformed event-stream frame".to_owned(), true);
                return;
            }
            if self.buffer.len() < total_len {
                return;
            }
            let frame: Vec<u8> = self.buffer.drain(..total_len).collect();
            self.frame(&frame, headers_len);
        }
    }

    fn finish(&mut self) {
        self.reply.cut_off();
    }

    fn reply(&mut self) -> &mut ReplyEvents {
        &mut self.reply
    }
}
