//! How full the model's context is.

use ez_models::Message;
use ez_protocol::ToolResult;

use crate::session::Session;

/// How large a conversation is, in the provider's own count.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Counted {
    /// How many messages it had then.
    messages: usize,
    tokens: u64,
}

impl Counted {
    /// `None` when the provider did not count.
    pub(crate) fn new(messages: usize, tokens: u64) -> Option<Self> {
        (tokens > 0).then_some(Self { messages, tokens })
    }
}

impl Session {
    /// Current best estimate of tokens in the conversation.
    pub(crate) fn estimated_tokens(&self) -> u64 {
        let (from, counted) = self
            .counted
            .map_or((0, 0), |counted| (counted.messages, counted.tokens));
        counted + estimate(&self.messages[from..])
    }

    /// Whether the conversation has reached `limit` tokens. Never when the limit is not known.
    pub(crate) fn is_full(&self, limit: Option<u64>) -> bool {
        limit.is_some_and(|limit| self.estimated_tokens() >= limit)
    }
}

/// About how many tokens messages have: four bytes to a token is the usual rule of thumb.
pub(crate) fn estimate(messages: &[Message]) -> u64 {
    messages.iter().map(size).sum::<usize>().div_ceil(4) as u64
}

/// The most that one image takes on current Claude models, by their documentation.
const IMAGE_TOKENS: usize = 4_784;

fn size(message: &Message) -> usize {
    match message {
        Message::System { text } | Message::User { text } => text.len(),
        Message::Image(_) => IMAGE_TOKENS * 4,
        Message::Model { text, calls, .. } => {
            let calls = calls.iter().map(|call| call.name.len() + call.input.to_string().len());
            text.len() + calls.sum::<usize>()
        }
        Message::Tool { result, .. } => match result {
            ToolResult::Ok { output } => output.to_string().len(),
            ToolResult::Pictures { text, images } => text.len() + images.len() * IMAGE_TOKENS * 4,
            ToolResult::Error { message } => message.len(),
        },
    }
}
