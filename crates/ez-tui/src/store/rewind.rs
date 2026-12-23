//! The turns a session can go back to, as the rewind dialog lists them.

use serde::{Deserialize, Serialize};

/// A turn the session can go back to, and what going back would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewindPoint {
    /// The turn that stays; 0 is the start of the session.
    pub turn: u64,
    /// The start of the message that began it.
    pub label: String,
    /// Each file that would change, and how.
    pub files: Vec<(String, FileEffect)>,
}

/// What going back does to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileEffect {
    /// Its last change is undone; this many lines were added and removed.
    Undone {
        /// Lines the session added.
        added: usize,
        /// Lines the session removed.
        removed: usize,
    },
    /// The session made it, so it goes.
    Removed,
    /// It changed outside the session and stays as it is.
    Kept,
}
