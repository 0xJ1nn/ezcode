//! The contract every model adapter implements, and the request it answers.

use std::pin::Pin;
use std::sync::Arc;

use ez_protocol::{Effort, Event, Image, ImageType, ModelId, Thinking, Thinks, ToolResult};
use futures_core::Stream;
use serde_json::Value;

/// One message the request continues from.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The instructions the session runs under.
    System {
        /// What they say.
        text: String,
    },
    /// What the user wrote.
    User {
        /// What it says.
        text: String,
    },
    /// An image that belongs to the message of the user before it.
    Image(Arc<Image>),
    /// What the model answered on an earlier turn.
    Model {
        /// What it said, empty when it only called tools.
        text: String,
        /// The tools it called, in the order it called them.
        calls: Vec<ToolCall>,
        /// The reply as the provider wrote it, when it wants it back that way.
        kept: Option<KeptReply>,
    },
    /// What one of the model's tool calls produced.
    Tool {
        /// The identifier the call carried.
        call_id: String,
        /// How the call ended.
        result: ToolResult,
    },
}

/// A reply in the form of the provider that wrote it: signed thinking, encrypted reasoning and the like.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptReply {
    /// The model that wrote it.
    pub model: ModelId,
    /// What to send back, in the shape of that provider's API.
    pub reply: Value,
}

impl KeptReply {
    /// What to send back to `model`. Nothing when another model wrote it, which could not read it.
    pub(crate) fn for_model<'a>(kept: Option<&'a Self>, model: &ModelId) -> Option<&'a Value> {
        kept.filter(|kept| kept.model == *model).map(|kept| &kept.reply)
    }
}

/// A tool call the model made on an earlier turn.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// The identifier its result carries.
    pub call_id: String,
    /// The tool's name.
    pub name: String,
    /// The arguments the model passed.
    pub input: Value,
}

/// A tool the model may call this turn.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// The name the resulting call carries.
    pub name: String,
    /// What the tool does, in words the model reads.
    pub description: String,
    /// The JSON Schema of the tool's input.
    pub input_schema: Value,
}

/// What a model can do that a request has to respect.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Limits {
    /// What can be chosen about its thinking.
    pub thinks: Thinks,
    /// The longest reply it can write, in tokens, when known.
    pub max_output: Option<u64>,
    /// The context window the model can hold, when known.
    pub context_window: Option<u64>,
    /// How many tokens a conversation may reach before it has to be compacted, when known.
    pub compact_at: Option<u64>,
    /// Whether it reads images, when known.
    pub reads_images: Option<bool>,
    /// Whether it can call tools, when known. `None` leaves the tools on offer.
    pub supports_tools: Option<bool>,
    /// The most letters of base64 an image may have, when the provider has such a limit.
    pub max_image: Option<u64>,
    /// The image formats the provider does not accept.
    pub refused_images: &'static [ImageType],
}

/// Where a conversation has to be compacted, in tokens. A tenth of the window stays free, or room for the longest
/// reply when that is more. Some models could fill most of the window with one reply: a quarter is enough for them.
pub fn compact_at(window: u64, max_input: Option<u64>, max_output: Option<u64>) -> Option<u64> {
    let reply = max_output.unwrap_or(0).min(window / 4);
    let input = max_input.unwrap_or(window).min(window);
    (window > 0).then(|| (input - input / 10).min(window - reply))
}

/// What one call to a provider asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// The session the turn belongs to; every event of the reply carries it.
    pub session_id: String,
    /// The identifier the reply's events carry.
    pub message_id: String,
    /// The model to ask.
    pub model: ModelId,
    /// The conversation so far, oldest first.
    pub messages: Vec<Message>,
    /// The tools the model may call.
    pub tools: Vec<ToolSpec>,
    /// How hard the user wants the model to think.
    pub effort: Effort,
    /// What the catalog knows about this model.
    pub limits: Limits,
}

impl Request {
    /// What to tell the model about thinking.
    pub(crate) fn thinking(&self) -> Thinking {
        self.limits.thinks.ask(self.effort)
    }
}

/// One model provider, which turns a request into the events of the turn it answers.
pub trait Provider {
    /// Streams the turn this request starts, as the events a session publishes.
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send;

    /// What is known about the model it asks.
    fn limits(&self) -> Limits {
        Limits::default()
    }
}

/// Any [`Provider`] behind a pointer, for a model that is picked while the program runs.
pub trait AnyProvider: Send + Sync {
    /// Does what [`Provider::stream`] does.
    fn stream_any(&self, request: Request) -> Pin<Box<dyn Stream<Item = Event> + Send + '_>>;

    /// Does what [`Provider::limits`] does.
    fn limits_any(&self) -> Limits;
}

impl<P: Provider + Send + Sync> AnyProvider for P {
    fn stream_any(&self, request: Request) -> Pin<Box<dyn Stream<Item = Event> + Send + '_>> {
        Box::pin(self.stream(request))
    }

    fn limits_any(&self) -> Limits {
        self.limits()
    }
}

#[cfg(test)]
mod tests {
    use super::compact_at;

    #[test]
    fn a_conversation_is_compacted_while_there_is_room_for_a_reply() {
        // Room for the longest reply.
        assert_eq!(compact_at(1_000_000, None, Some(128_000)), Some(872_000));
        // A tenth, when the reply needs less or its length is not known.
        assert_eq!(compact_at(200_000, None, Some(8_000)), Some(180_000));
        assert_eq!(compact_at(32_768, None, None), Some(29_492));
        // The provider takes less than the window.
        assert_eq!(compact_at(1_050_000, Some(922_000), Some(128_000)), Some(829_800));
        // A reply that could fill the window does not leave the conversation without any.
        assert_eq!(compact_at(262_144, None, Some(262_144)), Some(196_608));
        assert_eq!(compact_at(0, None, None), None, "an unknown window");
    }
}
