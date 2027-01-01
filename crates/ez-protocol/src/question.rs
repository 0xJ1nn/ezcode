//! What the user is asked before a tool call runs, and the answer.

use serde::{Deserialize, Serialize};

/// One tool call waiting for the user's word, in the words the screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// What it does, as in "wants to run".
    pub verb: String,
    /// The command, file or address it does it to. "Always" allows exactly this.
    pub target: String,
    /// The rest of what it would do, line by line: the message of a commit, the text of an edit.
    pub detail: Vec<String>,
    /// True when the model read a web page earlier in this turn, so "always" is not offered.
    pub untrusted: bool,
}

/// User choice when prompted for permission on a tool call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalReply {
    /// Run this call once.
    AllowOnce,
    /// Run this call, and allow exactly the same one until the turn ends.
    AllowAlways,
    /// Refuse the call and tell the model why.
    Deny,
    /// Refuse the call and tell the model what the user wrote instead.
    Reply(String),
    /// The mode changed while the question was open, so what the new one says counts.
    Recheck,
}

/// A pending permission confirmation shown inline in the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApproval {
    /// Tells this question from the ones before it, so a late answer never reaches the next one.
    pub number: u64,
    /// What would run or change.
    pub question: Question,
    /// Whether everything it would do is shown, or only the start.
    pub open: bool,
}
