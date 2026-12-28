//! A session on disk, as a list shows it.

use serde::{Deserialize, Serialize};

/// A session on disk, as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSession {
    /// Session identifier.
    pub id: String,
    /// The start of its first message.
    pub title: String,
    /// The folder it works in.
    pub folder: String,
    /// The model it last talked to, as `provider/model`.
    pub model: String,
    /// How many messages the user sent.
    pub turns: u64,
    /// When it was last used, in seconds since 1970.
    pub active_at: u64,
}
