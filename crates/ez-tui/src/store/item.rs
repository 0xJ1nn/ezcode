//! What the transcript holds: messages, thinking, steps, notices and errors.

use ez_client::reading::TodoItem;
use ez_protocol::{ModelId, PermissionMode, Plan, PlanState, TokenUsage};

/// One rendered transcript item in the active session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptItem {
    /// User prompt message.
    User {
        /// The message's identifier in the session.
        id: String,
        /// Timestamp string (`HH:MM:SS`).
        at: String,
        /// Prompt body.
        text: String,
        /// Whether it was sent into a turn that was already running.
        steer: bool,
    },
    /// Streamed model reasoning text (collapsed or expanded).
    Thinking {
        /// Timestamp string.
        at: String,
        /// Accumulated reasoning text.
        text: String,
        /// Clock reading when thinking started.
        started_ms: u64,
        /// Clock reading when thinking ended.
        ended_ms: Option<u64>,
        /// Whether the folded line is opened.
        open: bool,
    },
    /// Model assistant reply text.
    Reply {
        /// Timestamp string.
        at: String,
        /// Accumulated reply text.
        text: String,
    },
    /// Tool call line with optional result or diff preview.
    Tool {
        /// Call identifier.
        call_id: String,
        /// Timestamp string (`HH:MM:SS`).
        at: String,
        /// Tool name (`read`, `edit`, `write`, `shell`, `search`, `git`, `web`).
        name: String,
        /// Short argument preview.
        arg: String,
        /// Completed result text when finished.
        output: Option<String>,
        /// Whether the call failed.
        failed: bool,
        /// Clock reading when the call started.
        started_ms: u64,
        /// Clock reading when the result arrived.
        ended_ms: Option<u64>,
        /// Whether all of the output is shown.
        open: bool,
    },
    /// Inline status divider (model switch, rewind, compaction).
    Notice {
        /// What kind of change it marks.
        mark: Mark,
        /// Notice message.
        text: String,
        /// Size of the summary this notice records, or 0 for other notices.
        summary_tokens: u64,
    },
    /// What the model would do, in Plan mode, and what became of it.
    Plan {
        /// The plan's identifier in the session.
        id: String,
        /// When it was written, accepted or put away.
        at: String,
        /// What it says.
        plan: Plan,
        /// Whether it waits, is out of the way or was accepted.
        state: PlanState,
    },
    /// The message that has a plan built, shown as the change of mode it is.
    Building {
        /// The message's identifier in the session.
        id: String,
        /// Timestamp string.
        at: String,
        /// What the model reads.
        text: String,
        /// The mode the plan is built in.
        mode: PermissionMode,
    },
    /// The steps of an accepted plan, and how far they are.
    Todo {
        /// Timestamp string.
        at: String,
        /// Every step, in order.
        steps: Vec<TodoItem>,
    },
    /// Recoverable or fatal error row.
    Error {
        /// Error explanation.
        message: String,
        /// Whether retry may succeed.
        retryable: bool,
    },
    /// Token line that closes a finished turn.
    TurnEnd {
        /// Timestamp string.
        at: String,
        /// Permission mode active when the turn finished.
        mode: PermissionMode,
        /// Model active when the turn finished.
        model: ModelId,
        /// Turn duration in milliseconds.
        duration_ms: u64,
        /// Token usage for the turn.
        usage: TokenUsage,
        /// Turn cost in micro-dollars.
        cost_micros: u64,
        /// Size of the conversation after the turn's last reply, in tokens.
        context_tokens: u64,
        /// Whether any reply in this turn had no known price.
        unpriced: bool,
        /// Whether the turn ended with an error.
        failed: bool,
    },
}

/// The sign in front of a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Something worth a line.
    Note,
    /// The session went back.
    Back,
    /// The model changed.
    Switch,
}

impl TranscriptItem {
    /// A plain notice.
    pub fn note(text: impl Into<String>) -> Self {
        Self::Notice {
            mark: Mark::Note,
            text: text.into(),
            summary_tokens: 0,
        }
    }
}
