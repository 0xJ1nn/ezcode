//! Model providers: logins, the model catalog, and streaming over the API formats they share.

pub mod address;
pub mod anthropic;
mod anthropic_request;
pub mod bedrock;
mod bedrock_request;
mod call_input;
pub mod catalog;
pub mod catalog_refresh;
mod chat_decoder;
mod chat_reasoning;
mod chat_request;
mod chat_usage;
pub mod compat;
pub mod effort;
pub mod gemini;
mod gemini_request;
pub mod home;
mod http;
mod identity;
mod image;
mod key_check;
mod local;
pub mod mistral;
pub mod openai_chat;
pub mod openai_responses;
mod overflow;
pub mod provider;
pub mod providers;
mod refusal;
mod reply;
mod reply_stream;
mod responses_request;
mod sse;
mod turns;

#[cfg(feature = "fake")]
pub mod fake;

pub use address::{AddressError, check_address, is_here, is_local_url};
pub use anthropic::AnthropicMessages;
pub use bedrock::BedrockConverse;
pub use call_input::UNREADABLE;
pub use catalog::{Catalog, ModelEntry, SwitchNotice, switch_model};
pub use catalog_refresh::{CATALOG_CHECK, MODELS_DEV_URL, default_catalog_cache_path, parse_models_dev_json};
pub use compat::{Compat, MaxTokensField, ThinkingFormat, ToolIdStyle};
pub use effort::{Effort, Thinking, Thinks};
pub use gemini::GoogleGemini;
pub use image::image_from_bytes;
pub use key_check::{KeyCheck, check_key};
pub use local::{installed_models, installed_models_with, local_address, wants_key, wants_key_for};
pub use mistral::MistralChat;
pub use openai_chat::OpenAiChat;
pub use openai_responses::OpenAiResponses;
pub use overflow::is_too_long;
pub use provider::{KeptReply, Limits, Message, Provider, Request, ToolCall, ToolSpec, compact_at};
pub use providers::{ApiFormat, ProviderEntry, key_envs_for};
pub use reply::{ReplyDecoder, ReplyEvents};
