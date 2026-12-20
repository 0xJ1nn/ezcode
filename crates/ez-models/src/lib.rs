//! Model providers: logins, the model catalog, and streaming over the API formats they share.

mod chat_decoder;
mod chat_request;
mod chat_usage;
pub mod openai_chat;
pub mod provider;

#[cfg(feature = "fake")]
pub mod fake;

pub use openai_chat::OpenAiChat;
pub use provider::{Provider, Request};
