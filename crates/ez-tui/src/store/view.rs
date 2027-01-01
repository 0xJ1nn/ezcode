//! One session as the screen knows it: its transcript, its numbers and the prompt being written for it.

use std::collections::BTreeSet;

use ez_core::clock::new_session_id;
use ez_protocol::{ChangedFile, MemberState, ModelId, PendingApproval, PermissionMode, Plan, RewindPoint, TokenUsage};

use crate::prompt::paste::PasteTag;
use crate::screens::DrawnItems;
use crate::store::{Changes, Speed, TodoItem, TranscriptItem};
use crate::theme::Hue;

/// What a session nobody has written in is called.
pub const UNTITLED: &str = "new session";

/// Everything on screen that belongs to one session. Switching tabs swaps it whole.
#[derive(Debug, Clone)]
pub struct SessionView {
    /// Session identifier.
    pub id: String,
    /// Current working directory display label.
    pub cwd: String,
    /// Active git branch label.
    pub branch: Option<String>,
    /// Active session title.
    pub title: String,
    /// Active model identifier.
    pub model: ModelId,
    /// The model before the one picked here, until the session has switched.
    pub switched_from: Option<ModelId>,
    /// Active permission mode (`Ask` or `Build`).
    pub mode: PermissionMode,
    /// Current status of the solo session runner.
    pub member_state: MemberState,
    /// Tokens in the conversation as of the last reply.
    pub context_tokens: u64,
    /// Estimated tokens in the summary that replaced the conversation after compacting.
    pub context_summary_tokens: u64,
    /// The first transcript item the model still has word for word.
    pub context_from: usize,
    /// Whether some of the usage has no known price.
    pub unpriced: bool,
    /// Accumulated token totals for the session.
    pub usage: TokenUsage,
    /// Accumulated USD cost estimate.
    pub cost_usd: f64,
    /// Transcript entries shown in order.
    pub transcript: Vec<TranscriptItem>,
    /// Whether the last transcript error came from a missing provider key.
    pub key_error: bool,
    /// Scroll offset measured in lines up from bottom.
    pub scroll: usize,
    /// Current prompt editor buffer.
    pub input: String,
    /// The text in `input` the host has already been told about.
    pub input_kept: String,
    /// Folded long pastes keyed by their single-character token.
    pub pastes: Vec<PasteTag>,
    /// Selected row in the slash command list.
    pub slash_pick: usize,
    /// True after Esc dismissed the slash list for the current text.
    pub slash_closed: bool,
    /// Character cursor offset inside `input`.
    pub input_cursor: usize,
    /// Active recall index inside `input_history` (`None` when typing fresh text).
    pub history_idx: Option<usize>,
    /// Unsent draft kept while walking through `input_history`, with its paste tags.
    pub history_draft: Option<(String, Vec<PasteTag>)>,
    /// Prompts queued while a turn is running.
    pub queued: Vec<String>,
    /// The model's own list of steps.
    pub todo: Vec<TodoItem>,
    /// Every list of the session with the call that set it, so a rewind can show the one that remains.
    pub(super) todo_lists: Vec<(String, Vec<TodoItem>)>,
    /// The message that has an accepted plan built, until it comes: its id, the mode and the plan.
    pub(super) taken: Option<(String, PermissionMode, Plan)>,
    /// Files that differ from how the session found them.
    pub files: Vec<ChangedFile>,
    /// The diff viewer.
    pub changes: Changes,
    /// The project's files, once `@` was typed.
    pub project_files: Vec<String>,
    /// The skills this session can open, once it runs.
    pub skills: Option<Vec<(String, String)>>,
    /// Messages on their way into the running turn.
    pub steering: Vec<String>,
    /// Active permission prompt awaiting a reply.
    pub pending_approval: Option<PendingApproval>,
    /// Turns the session can go back to, oldest first, starting with 0 for its start.
    pub rewind_points: Vec<RewindPoint>,
    /// Whether a turn is running from the UI's point of view.
    pub turn_active: bool,
    /// Whether the active turn has a reply with no known price.
    pub turn_unpriced: bool,
    /// Clock reading when the active turn started.
    pub turn_started_ms: Option<u64>,
    /// How long the active turn had run when this window came to it.
    pub turn_ran_ms: u64,
    /// How fast the model writes.
    pub speed: Speed,
    /// Token usage before the active turn started.
    pub turn_start_usage: TokenUsage,
    /// Cost before the active turn started.
    pub turn_start_cost: f64,
    /// How many lines the transcript had when it was last drawn.
    pub lines_drawn: usize,
    /// How the finished items look, kept between frames.
    pub drawn: DrawnItems,
    /// Whether a turn ended while another session was on screen.
    pub done_unseen: bool,
    /// Per-session verbose override (`^o`) expanding or collapsing tool groups, outputs, and thinking blocks.
    pub expand_all: Option<bool>,
    /// Tool call groups explicitly expanded by clicking their summary row (keyed by first `call_id`).
    pub open_groups: BTreeSet<String>,
}

impl SessionView {
    /// A session that has not said anything yet.
    pub fn new(cwd: impl Into<String>, model: ModelId, mode: PermissionMode) -> Self {
        Self::with_id(new_session_id(), cwd, model, mode)
    }

    /// An empty view of a session that already has an id.
    pub fn with_id(id: String, cwd: impl Into<String>, model: ModelId, mode: PermissionMode) -> Self {
        let none = TokenUsage {
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        };
        Self {
            id,
            cwd: cwd.into(),
            branch: None,
            title: UNTITLED.to_owned(),
            model,
            switched_from: None,
            mode,
            member_state: MemberState::Idle,
            context_tokens: 0,
            context_summary_tokens: 0,
            context_from: 0,
            unpriced: false,
            usage: none,
            cost_usd: 0.0,
            transcript: Vec::new(),
            key_error: false,
            scroll: 0,
            input: String::new(),
            input_kept: String::new(),
            pastes: Vec::new(),
            slash_pick: 0,
            slash_closed: false,
            input_cursor: 0,
            history_idx: None,
            history_draft: None,
            queued: Vec::new(),
            todo: Vec::new(),
            todo_lists: Vec::new(),
            taken: None,
            files: Vec::new(),
            changes: Changes::default(),
            project_files: Vec::new(),
            skills: None,
            steering: Vec::new(),
            pending_approval: None,
            rewind_points: Vec::new(),
            turn_active: false,
            turn_unpriced: false,
            turn_started_ms: None,
            turn_ran_ms: 0,
            speed: Speed::default(),
            turn_start_usage: none,
            turn_start_cost: 0.0,
            lines_drawn: 0,
            drawn: DrawnItems::default(),
            done_unseen: false,
            expand_all: None,
            open_groups: BTreeSet::new(),
        }
    }

    /// Whether a turn is running or waiting for the user.
    pub fn is_busy(&self) -> bool {
        self.member_state != MemberState::Idle
    }

    /// The colour of what it is doing. `None` while it does nothing.
    pub fn hue(&self) -> Option<Hue> {
        match self.member_state {
            _ if self.pending_approval.is_some() => Some(Hue::Acc),
            MemberState::Idle => None,
            MemberState::Thinking => Some(Hue::Vio),
            MemberState::Tool => Some(Hue::Ok),
            MemberState::NeedsYou => Some(Hue::Acc),
        }
    }

    /// Whether the session waits for the user.
    pub fn needs_you(&self) -> bool {
        self.pending_approval.is_some() || self.member_state == MemberState::NeedsYou
    }

    /// Whether nothing was ever said in it.
    pub fn is_empty(&self) -> bool {
        self.transcript.is_empty() && !self.is_busy()
    }

    /// How many turns the user has started.
    pub fn turns(&self) -> usize {
        let sent = |item: &&TranscriptItem| {
            matches!(
                item,
                TranscriptItem::User { steer: false, .. } | TranscriptItem::Building { .. }
            )
        };
        self.transcript.iter().filter(sent).count()
    }
}
