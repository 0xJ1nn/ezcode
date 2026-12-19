//! The contract every model adapter implements, and the request it answers.

use ez_protocol::{Event, ModelId};
use futures_core::Stream;
use serde_json::Value;

/// Who wrote one message of a request's conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The instructions the session runs under.
    System,
    /// The user.
    User,
    /// The model, on an earlier turn.
    Model,
}

/// One message the request continues from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Who wrote the message.
    pub role: Role,
    /// What it says.
    pub text: String,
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
}

/// One model provider, which turns a request into the events of the turn it answers.
pub trait Provider {
    /// Streams the turn this request starts, as the events a session publishes.
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send;
}
