//! Durable cross-member and cross-session messaging with sender attribution, taint propagation, and loop guard.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::member::CrewError;

/// Delivery behavior of a cross-member message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// Waits until the recipient's next turn; does not wake it.
    Note,
    /// Wakes the recipient or queues for its next turn, expecting an answer.
    Question,
    /// Reaches the recipient between two steps of an active turn.
    Now,
    /// Ends the recipient's running turn.
    Stop,
}

/// One persisted message between crew members or sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMessage {
    /// Unique monotonic id.
    pub id: u64,
    /// Sender identifier (crew slug or session id; never impersonates the user).
    pub from: String,
    /// Recipient identifier (crew slug, session id, or chat id).
    pub to: String,
    /// Delivery semantics.
    pub kind: MessageKind,
    /// Plain text body.
    pub body: String,
    /// True if the sender already read external web/MCP text in its turn; recipient must also treat turn as untrusted.
    pub untrusted: bool,
    /// RFC 3339 timestamp when persisted.
    pub at: String,
}

impl CrewMessage {
    /// Formats the message for delivery into another session so it never looks like a user prompt.
    pub fn as_context_line(&self) -> String {
        let mark = if self.untrusted {
            " [untrusted external context]"
        } else {
            ""
        };
        format!(
            "From crew member `{}` ({:?}){mark}: {}",
            self.from, self.kind, self.body
        )
    }
}

/// Append-only JSONL message log ensuring every message is on disk before it counts as sent.
pub struct MessageStore {
    path: PathBuf,
    messages: Vec<CrewMessage>,
}

impl MessageStore {
    /// Opens or creates a persisted message store at `path`.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, CrewError> {
        let path = path.into();
        let mut messages = Vec::new();
        if path.is_file() {
            let raw = fs::read_to_string(&path).map_err(|error| CrewError::Io {
                path: path.clone(),
                message: error.to_string(),
            })?;
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                if let Ok(msg) = serde_json::from_str::<CrewMessage>(line) {
                    messages.push(msg);
                }
            }
        }
        Ok(Self { path, messages })
    }

    /// Persists a message to disk before returning it. Never loses a sent message on restart.
    pub fn send(
        &mut self,
        from: impl Into<String>,
        to: impl Into<String>,
        kind: MessageKind,
        body: impl Into<String>,
        untrusted: bool,
    ) -> Result<CrewMessage, CrewError> {
        let next_id = self.messages.last().map_or(1, |m| m.id + 1);
        let msg = CrewMessage {
            id: next_id,
            from: from.into(),
            to: to.into(),
            kind,
            body: body.into(),
            untrusted,
            at: ez_core::clock::rfc3339_now(),
        };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| CrewError::Io {
                path: parent.to_path_buf(),
                message: error.to_string(),
            })?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| CrewError::Io {
                path: self.path.clone(),
                message: error.to_string(),
            })?;
        let line = serde_json::to_string(&msg).map_err(|error| CrewError::Invalid(error.to_string()))?;
        writeln!(file, "{line}").map_err(|error| CrewError::Io {
            path: self.path.clone(),
            message: error.to_string(),
        })?;
        file.flush().map_err(|error| CrewError::Io {
            path: self.path.clone(),
            message: error.to_string(),
        })?;
        self.messages.push(msg.clone());
        Ok(msg)
    }

    /// Returns all persisted messages readable by the user.
    pub fn all(&self) -> &[CrewMessage] {
        &self.messages
    }

    /// Returns messages addressed to `recipient` after `after_id`.
    pub fn inbox(&self, recipient: &str, after_id: u64) -> Vec<&CrewMessage> {
        self.messages
            .iter()
            .filter(|m| m.to == recipient && m.id > after_id)
            .collect()
    }

    /// True if two members are sending identical messages back and forth in a loop.
    pub fn is_repeating_pair(&self, a: &str, b: &str) -> bool {
        let pair: Vec<&CrewMessage> = self
            .messages
            .iter()
            .rev()
            .filter(|m| (m.from == a && m.to == b) || (m.from == b && m.to == a))
            .take(6)
            .collect();
        if pair.len() < 4 {
            return false;
        }
        let first = pair[0].body.trim();
        let repeats = pair.iter().filter(|m| m.body.trim() == first).count();
        repeats >= 3
    }

    /// Path of the underlying log file.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::{MessageKind, MessageStore};

    #[test]
    fn persists_before_returning_and_detects_loops() -> Result<(), crate::member::CrewError> {
        let path = std::env::temp_dir().join(format!("ez-crew-msg-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = MessageStore::open(&path)?;
        let m1 = store.send("iris", "moss", MessageKind::Question, "run tests?", true)?;
        assert!(m1.as_context_line().contains("untrusted"));
        assert!(m1.as_context_line().contains("iris"));
        store.send("moss", "iris", MessageKind::Question, "run tests?", false)?;
        store.send("iris", "moss", MessageKind::Question, "run tests?", false)?;
        store.send("moss", "iris", MessageKind::Question, "run tests?", false)?;
        assert!(store.is_repeating_pair("iris", "moss"));

        let reopened = MessageStore::open(&path)?;
        assert_eq!(reopened.all().len(), 4);
        let _ = std::fs::remove_file(&path);
        Ok(())
    }
}
