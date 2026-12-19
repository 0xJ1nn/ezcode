//! Model providers: logins, the model catalog, and streaming over the API formats they share.

pub mod provider;

#[cfg(feature = "fake")]
pub mod fake;

pub use provider::{Provider, Request};
