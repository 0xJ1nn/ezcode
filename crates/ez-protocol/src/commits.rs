//! The commits of a project's branch, as a window shows them.

use serde::{Deserialize, Serialize};

/// What the branch of a project looks back on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commits {
    /// How many were made each day, the oldest day first. The last one is today.
    pub per_day: Vec<u32>,
    /// The last ones, the newest first.
    pub last: Vec<Commit>,
}

/// One commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    /// The first line of its message.
    pub subject: String,
    /// When it was made: the time today, the day of the week in the last days, or else the date.
    pub when: String,
}
