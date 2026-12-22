//! Actions emitted by `ez-tui` and updates sent back from the session runner.

use ez_core::{ApprovalReply, PermissionMode, Setting};
use ez_models::Catalog;
use ez_protocol::Event as CoreEvent;

use crate::store::{PendingApproval, RewindPoint};

/// User-initiated side effect requested by `ez-tui` and executed by the host binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    /// Submit a new user prompt (or start the next queued prompt).
    SubmitPrompt(String),
    /// Reply to an active tool permission prompt.
    Approve(ApprovalReply),
    /// Try the failed turn again, without sending anything new.
    Retry,
    /// Cancel the currently running turn.
    Cancel,
    /// Work out what going back to each turn would do.
    ListRewind,
    /// Go back to the end of `turn`, files and conversation.
    RewindTo(u64),
    /// Switch the session's active model.
    SwitchModel {
        /// Provider identifier.
        provider: String,
        /// Model identifier inside that provider.
        id: String,
    },
    /// Update active permission mode without rewriting user config.
    SetMode(PermissionMode),
    /// Apply settings now and keep them in the user's config file.
    Save(Vec<Setting>),
    /// Store a provider API key in the OS keychain.
    SaveKey {
        /// Provider identifier.
        provider: String,
        /// Secret key text.
        key: String,
    },
    /// Load and replay an earlier session by id.
    ResumeSession(String),
    /// Fork an earlier session log into a new session id.
    ForkSession(String),
    /// Delete a saved session log file.
    DeleteSession(String),
    /// Start a fresh empty session.
    NewSession,
    /// Compact older conversation messages into a visible summary.
    Compact,
    /// Refresh terminal, config, tool, and key diagnostics.
    RerunDoctor,
}

/// Asynchronous state updates pushed from the host worker into `ez-tui`.
#[derive(Debug, Clone)]
pub enum UiUpdate {
    /// Live `ez-protocol` event published during a turn.
    Event(CoreEvent),
    /// Permission confirmation awaiting `y` / `a` / `n`.
    ApprovalRequest(PendingApproval),
    /// Refreshed `ez doctor` rows.
    DoctorRows(Vec<(String, String, &'static str, String)>),
    /// Refreshed saved sessions list `(id, title, model, turns)`.
    Sessions(Vec<(String, String, String, u64)>),
    /// The turns the session can go back to, oldest first.
    RewindPoints(Vec<RewindPoint>),
    /// Updated model catalog refreshed from cache or `models.dev`.
    Catalog(Catalog),
    /// Replaces the visible transcript by replaying stored session events.
    ReplaceTranscript {
        /// Resumed or new session id.
        session_id: String,
        /// Ordered events to replay into the transcript.
        events: Vec<CoreEvent>,
    },
    /// Inline notice appended to the active session transcript.
    Notice(String),
    /// Top-right toast banner.
    Toast {
        /// Short toast headline.
        text: String,
        /// Optional second line of context.
        sub: Option<String>,
        /// True when displaying an error.
        error: bool,
    },
}
