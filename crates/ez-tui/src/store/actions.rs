//! Actions emitted by `ez-tui` and updates sent back from the session runner.

use ez_core::{ApprovalReply, LayoutMode, Look, Motion, PermissionMode, StyleChoices};
use ez_models::Catalog;
use ez_protocol::Event as CoreEvent;

use crate::store::PendingApproval;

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
    /// Rewind file checkpoints back to `turn`.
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
    /// Persist user preferences to `~/.config/ezcode/config.jsonc`.
    SaveConfig {
        /// Selected colour look.
        look: Look,
        /// Selected motion intensity.
        motion: Motion,
        /// Selected adaptive layout mode.
        layout: LayoutMode,
        /// Mouse reporting enabled.
        mouse: bool,
        /// Step timestamps enabled.
        timestamps: bool,
        /// Default permission mode.
        permission_mode: PermissionMode,
        /// Active provider identifier.
        provider: String,
        /// Active model identifier.
        model: String,
        /// Whether onboarding has been completed.
        onboarded: bool,
        /// Element style choices.
        styles: StyleChoices,
    },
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
