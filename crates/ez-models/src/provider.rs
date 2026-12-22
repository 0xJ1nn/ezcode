//! The contract every model adapter implements, and the request it answers.

use ez_protocol::{Event, ModelId, ToolResult};
use futures_core::Stream;
use serde_json::Value;

use crate::effort::{Effort, Thinking, Thinks};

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
}
