//! What a session changed in a file.

use serde::{Deserialize, Serialize};

use crate::event::ChangedFile;

/// One changed file with its difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    /// Path, kind and counts.
    pub file: ChangedFile,
    /// Unified diff hunks, without file headers.
    pub diff: String,
    /// Whether something other than the session changed it since.
    pub changed_outside: bool,
}
