//! Application state, hit targets, transcript entries, and pure reducer for `ez-tui`.

pub mod actions;
mod events;
pub mod input_buf;

pub use actions::{UiAction, UiUpdate};

use ez_core::{LayoutMode, Look, Motion, PermissionMode, StyleChoices};
use ez_models::Catalog;
use ez_protocol::{MemberState, ModelId, TokenUsage};
use ratatui::layout::Rect;

use crate::commands::CommandId;

/// Every full-screen view and dialog in v0.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// First-run animation resolving the raised cube and tagline.
    Intro,
    /// Default first-run summary with immediate focused prompt.
    QuickStart,
    /// Seven-step guided setup (`ez setup`).
    Onboarding,
    /// Home launcher listing running/recent sessions and prompt.
    Home,
    /// Main adaptive session workspace.
    Session,
    /// Command palette overlay (`^p`).
    Palette,
    /// Model sets, models, and provider picker (`alt+p` / `F2`).
    Models,
    /// Provider login and OS keychain API key screen.
    Login,
    /// Saved sessions browser and search (`^s`).
    Sessions,
    /// Turn rewind preview dialog (`esc esc`).
    Rewind,
    /// Token, cache-hit, and cost breakdown screen.
    Usage,
    /// Context window breakdown and compaction screen.
    Context,
    /// Live configuration editor (`~/.config/ezcode/config.jsonc`).
    Settings,
    /// Loader gallery previewing all registered `ez-motion` loaders.
    Loaders,
    /// Keybindings help dialog (`?` / `F1`).
    Keys,
    /// Terminal and setup diagnostic checks (`ez doctor`).
    Doctor,
    /// Plain-text exit recap printed after leaving the alternate screen.
    ExitRecap,
}

/// One rendered transcript item in the active session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptItem {
    /// User prompt message.
    User {
        /// Timestamp string (`HH:MM:SS`).
        at: String,
        /// Prompt body.
        text: String,
    },
    /// Streamed model reasoning text (collapsed or expanded).
    Thinking {
        /// Timestamp string.
        at: String,
        /// Accumulated reasoning text.
        text: String,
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
        /// Tool name (`read`, `edit`, `write`, `shell`, `search`, `git`, `web`).
        name: String,
        /// Short argument preview.
        arg: String,
        /// Completed result text when finished.
        output: Option<String>,
        /// Whether the call failed.
        failed: bool,
    },
    /// Inline status divider (model switch, rewind, compaction).
    Notice {
        /// Notice message.
        text: String,
    },
    /// Recoverable or fatal error row.
    Error {
        /// Error explanation.
        message: String,
        /// Whether retry may succeed.
        retryable: bool,
    },
}

/// One session opened in this run, shown as a tab above the transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSession {
    /// Session identifier, empty until the session reports one.
    pub id: String,
    /// Session title.
    pub title: String,
}

/// A pending permission confirmation shown inline in the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    /// Human-readable description of the requested action.
    pub summary: String,
    /// True when the action originated from untrusted content (hides "always").
    pub untrusted: bool,
}

/// A clickable screen rectangle bound to a command or target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HitTarget {
    /// Bounding cell rectangle.
    pub rect: Rect,
    /// Target identifier matching `CommandSpec::click_target` or custom action.
    pub target: String,
}

/// Complete serializable-free UI state passed into pure screen renderers.
pub struct AppState {
    /// Active screen.
    pub screen: Screen,
    /// Active colour palette look.
    pub look: Look,
    /// Motion intensity preference.
    pub motion: Motion,
    /// Adaptive layout preference (`Auto`, `Compact`, `Wide`).
    pub layout_mode: LayoutMode,
    /// Whether mouse reporting is active.
    pub mouse_enabled: bool,
    /// Whether step timestamps are shown.
    pub timestamps: bool,
    /// Whether the right context sidebar is visible when space permits.
    pub show_sidebar: bool,
    /// Current working directory display label.
    pub cwd: String,
    /// Active git branch label.
    pub branch: String,
    /// Active session title.
    pub session_title: String,
    /// Active model identifier.
    pub model: ModelId,
    /// Active permission mode (`Ask` or `Build`).
    pub permission_mode: PermissionMode,
    /// Current status of the solo session runner.
    pub member_state: MemberState,
    /// Active elapsed animation clock in milliseconds.
    pub tick_ms: u64,
    /// Current context usage estimate (0..=100).
    pub context_percent: u8,
    /// Accumulated token totals for the session.
    pub usage: TokenUsage,
    /// Accumulated USD cost estimate.
    pub cost_usd: f64,
    /// Transcript entries shown in order.
    pub transcript: Vec<TranscriptItem>,
    /// Scroll offset measured in lines up from bottom.
    pub scroll: usize,
    /// Current prompt editor buffer.
    pub input: String,
    /// Character cursor offset inside `input`.
    pub input_cursor: usize,
    /// Previously submitted prompts for `↑`/`↓` recall.
    pub input_history: Vec<String>,
    /// Active recall index inside `input_history` (`None` when typing fresh text).
    pub history_idx: Option<usize>,
    /// Prompts queued while a turn is running.
    pub queued: Vec<String>,
    /// Command palette / search query string.
    pub query: String,
    /// Selected row index inside lists and dialogs.
    pub selected: usize,
    /// Sub-tab index (Model picker tabs, Onboarding step, Settings section).
    pub tab: usize,
    /// Active inline find query (`^f`), when open.
    pub find_open: bool,
    /// Active permission prompt awaiting a reply.
    pub pending_approval: Option<PendingApproval>,
    /// Optional status toast `(label, sub, is_error)`.
    pub toast: Option<(String, Option<String>, bool)>,
    /// Loaded model catalog for picker and cost calculations.
    pub catalog: Catalog,
    /// Saved session labels `(id, title, model, turns)`.
    pub sessions: Vec<(String, String, String, u64)>,
    /// Recorded rewind points `(turn, label)`.
    pub rewind_turns: Vec<(u64, String)>,
    /// Click targets collected during the latest render pass.
    pub hits: Vec<HitTarget>,
    /// Set true when the user requests exit.
    pub should_quit: bool,
    /// Last command invoked via key/palette/click (useful for tests).
    pub last_command: Option<CommandId>,
    /// Set to true when a prompt should be submitted to the engine.
    pub submitted_prompt: Option<String>,
    /// Tracked `/btw` ephemeral side question note.
    pub btw_note: Option<String>,
    /// Doctor check rows `(group, name, status, detail)`.
    pub doctor_rows: Vec<(String, String, &'static str, String)>,
    /// Index into `ez_motion::ALL` rendered in the Session stage card.
    pub stage_loader: usize,
    /// Whether first-run onboarding has been completed.
    pub onboarded: bool,
    /// Chosen style for each terminal element.
    pub styles: StyleChoices,
    /// Sessions opened in this run, in tab order.
    pub open_sessions: Vec<OpenSession>,
    /// Index of the open session inside `open_sessions`.
    pub current_tab: usize,
    /// Masked API key input buffer on the Login screen.
    pub login_input: String,
    /// True while typing a provider key on the Login screen.
    pub login_editing: bool,
    /// Pending side-effect actions drained by the terminal event loop.
    pub pending_actions: Vec<UiAction>,
}

impl AppState {
    /// Creates an initial state ready to render on the chosen starting screen.
    pub fn new(screen: Screen, cwd: impl Into<String>, model: ModelId) -> Self {
        Self {
            screen,
            look: Look::Void,
            motion: Motion::Full,
            layout_mode: LayoutMode::Auto,
            mouse_enabled: true,
            timestamps: true,
            show_sidebar: true,
            cwd: cwd.into(),
            branch: "main".to_owned(),
            session_title: "new session".to_owned(),
            model,
            permission_mode: PermissionMode::Build,
            member_state: MemberState::Idle,
            tick_ms: 0,
            context_percent: 4,
            usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
            },
            cost_usd: 0.0,
            transcript: Vec::new(),
            scroll: 0,
            input: String::new(),
            input_cursor: 0,
            input_history: Vec::new(),
            history_idx: None,
            queued: Vec::new(),
            query: String::new(),
            selected: 0,
            tab: 0,
            find_open: false,
            pending_approval: None,
            toast: None,
            catalog: Catalog::builtin(),
            sessions: Vec::new(),
            rewind_turns: Vec::new(),
            hits: Vec::new(),
            should_quit: false,
            last_command: None,
            submitted_prompt: None,
            btw_note: None,
            doctor_rows: Vec::new(),
            stage_loader: 1,
            onboarded: false,
            styles: StyleChoices::default(),
            open_sessions: vec![OpenSession {
                id: String::new(),
                title: "new session".to_owned(),
            }],
            current_tab: 0,
            login_input: String::new(),
            login_editing: false,
            pending_actions: Vec::new(),
        }
    }

    /// Queues a `UiAction` for the host worker to execute.
    pub fn push_action(&mut self, action: UiAction) {
        self.pending_actions.push(action);
    }

    /// Builds a `UiAction::SaveConfig` snapshot from the current UI settings.
    pub fn save_config_action(&self) -> UiAction {
        UiAction::SaveConfig {
            look: self.look,
            motion: self.motion,
            layout: self.layout_mode,
            mouse: self.mouse_enabled,
            timestamps: self.timestamps,
            permission_mode: self.permission_mode,
            provider: self.model.provider.clone(),
            model: self.model.id.clone(),
            onboarded: self.onboarded,
            styles: self.styles.clone(),
        }
    }

    /// Registers one clickable rectangle for pointer hit-testing.
    pub fn add_hit(&mut self, rect: Rect, target: impl Into<String>) {
        self.hits.push(HitTarget {
            rect,
            target: target.into(),
        });
    }

    /// Finds the topmost hit target containing `(col, row)`.
    pub fn hit_at(&self, col: u16, row: u16) -> Option<&str> {
        self.hits
            .iter()
            .rev()
            .find(|hit| {
                col >= hit.rect.x
                    && col < hit.rect.x.saturating_add(hit.rect.width)
                    && row >= hit.rect.y
                    && row < hit.rect.y.saturating_add(hit.rect.height)
            })
            .map(|hit| hit.target.as_str())
    }

    /// Applies one `CommandId` triggered by keyboard, pointer click, or command palette.
    pub fn run_command(&mut self, cmd: CommandId) {
        self.last_command = Some(cmd);
        self.query.clear();
        self.selected = 0;
        match cmd {
            CommandId::Home => self.screen = Screen::Home,
            CommandId::Sessions => self.screen = Screen::Sessions,
            CommandId::NewSession => {
                let fresh = self
                    .open_sessions
                    .get(self.current_tab)
                    .is_some_and(|open| open.id.is_empty() && open.title == "new session")
                    && self.transcript.is_empty();
                if !fresh {
                    self.open_sessions.push(OpenSession {
                        id: String::new(),
                        title: "new session".to_owned(),
                    });
                    self.current_tab = self.open_sessions.len().saturating_sub(1);
                }
                self.transcript.clear();
                self.rewind_turns.clear();
                self.pending_approval = None;
                self.session_title = "new session".to_owned();
                self.scroll = 0;
                self.screen = Screen::Session;
                self.push_action(UiAction::NewSession);
            }
            CommandId::Rewind => self.screen = Screen::Rewind,
            CommandId::Models => self.screen = Screen::Models,
            CommandId::Login => self.screen = Screen::Login,
            CommandId::Usage => self.screen = Screen::Usage,
            CommandId::Context => self.screen = Screen::Context,
            CommandId::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            CommandId::Loaders => self.screen = Screen::Loaders,
            CommandId::Settings => self.screen = Screen::Settings,
            CommandId::Keys => self.screen = Screen::Keys,
            CommandId::Doctor => self.screen = Screen::Doctor,
            CommandId::Palette => self.screen = Screen::Palette,
            CommandId::Find => {
                self.find_open = !self.find_open;
                self.screen = Screen::Session;
            }
            CommandId::CycleMode => {
                self.permission_mode = match self.permission_mode {
                    PermissionMode::Ask => PermissionMode::Build,
                    PermissionMode::Build => PermissionMode::Ask,
                };
                self.push_action(UiAction::SetMode(self.permission_mode));
            }
            CommandId::Compact => {
                self.transcript.push(TranscriptItem::Notice {
                    text: "context compaction requested".to_owned(),
                });
                self.push_action(UiAction::Compact);
            }
            CommandId::Quit => {
                self.screen = Screen::ExitRecap;
                self.should_quit = true;
            }
        }
    }
}
