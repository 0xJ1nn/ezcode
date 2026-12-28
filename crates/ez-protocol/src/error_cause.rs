//! Why a session failed, as far as a surface can help with it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What stands in the way when a session fails.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCause {
    /// The provider refused the key.
    Key,
    /// The plan, the balance or a quota at the provider is used up.
    Plan,
    /// The provider was busy, did not answer, or stopped in the middle of a reply.
    NoAnswer,
    /// Something the message alone explains.
    #[default]
    Other,
}

impl ErrorCause {
    /// Whether the message alone explains what happened.
    pub fn is_other(&self) -> bool {
        *self == Self::Other
    }
}
