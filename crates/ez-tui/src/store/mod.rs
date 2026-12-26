//! Application state, hit targets, transcript entries, and pure reducer for `ez-tui`.

pub mod actions;
mod changes;
mod commands;
pub mod connect;
mod events;
mod find;
mod home_scene;
pub mod input_buf;
mod item;
mod leaving;
pub(crate) mod models;
mod navigation;
mod numbers;
mod opening;
mod pick_search;
pub(crate) mod picks;
mod rewind;
mod sending;
pub mod setup;
mod speed;
mod tabs;
mod todo_steps;
mod tool_text;
mod view;

pub use actions::{SessionAction, Standing, UiAction, UiUpdate};
pub use changes::{Changes, FileDiff};
pub use find::Find;
pub use home_scene::HomeScene;
pub use item::{Mark, TranscriptItem};
pub use leaving::Leaving;
pub use picks::Pick;
pub use rewind::{FileEffect, RewindPoint};
pub use sending::Send;
pub use speed::Speed;
pub use tabs::Tabs;
pub use todo_steps::{TodoItem, TodoStatus};
pub use view::SessionView;

use std::collections::BTreeMap;

use ez_core::{LayoutMode, Look, Motion, PermissionMode, ProviderConfig, Question, StyleChoices, WhileWorking};
use ez_models::{Catalog, Effort, ModelEntry};
use ez_protocol::{MemberState, ModelId};
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::commands::CommandId;
use crate::layout::Panels;

/// Every full-screen view and dialog in v0.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Guided setup (`ez setup`).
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
    /// What the session changed, file by file.
    Diff,
    /// Token, cache-hit, and cost breakdown screen.
    Usage,
    /// Context window breakdown and compaction screen.
    Context,
    /// Live configuration editor (`~/.config/ezcode/config.jsonc`).
    Settings,
    /// Loader gallery previewing all registered `ez-motion` loaders.
    Loaders,
    /// Help screen with commands and shortcuts (`?` / `F1`).
    Keys,
    /// Terminal and setup diagnostic checks (`ez doctor`).
    Doctor,
    /// What to do with the sessions that are running, asked before ez quits.
    Quit,
    /// Plain-text exit recap printed after leaving the alternate screen.
    ExitRecap,
}

/// A session on disk, as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSession {
    /// Session identifier.
    pub id: String,
    /// The start of its first message.
    pub title: String,
    /// The folder it works in.
    pub folder: String,
    /// The model it last talked to, as `provider/model`.
    pub model: String,
    /// How many messages the user sent.
    pub turns: u64,
    /// When it was last used, in seconds since 1970.
    pub active_at: u64,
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
    /// Screens to go back to, oldest first. Empty on Home and Session.
    pub back: Vec<Screen>,
    /// Where setup returns when it ends.
    pub setup_return: Option<Screen>,
    /// Scroll offset in rows for scrollable pages (Help, Usage, Doctor).
    pub page_scroll: usize,
    /// The selected queued message while the queue dock has keyboard focus.
    pub queue_focus: Option<usize>,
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
    /// When `^c` was last pressed with nothing left to stop; pressed again soon, it quits.
    pub quit_armed_ms: Option<u64>,
    /// The session a deletion was asked for, and when.
    pub delete_asked: Option<(String, u64)>,
    /// When escape was last pressed with nothing to close; twice in a row opens rewind.
    pub escaped_ms: Option<u64>,
    /// Which side panels show.
    pub panels: Panels,
    /// The configured model, when no catalog knows it.
    pub own_model: Option<ModelEntry>,
    /// Per-provider settings from the user's config, by name.
    pub provider_configs: BTreeMap<String, ProviderConfig>,
    /// The open connect form, when a provider is being added or given an address.
    pub connect: Option<connect::ConnectForm>,
    /// The session on screen.
    pub view: SessionView,
    /// The other open sessions, and the order of their tabs.
    pub tabs: Tabs,
    /// The picked row of the mode menu, while it is open.
    pub mode_menu: Option<usize>,
    /// The mode new sessions start in.
    pub default_mode: PermissionMode,
    /// Active elapsed animation clock in milliseconds.
    pub tick_ms: u64,
    /// Last rendered terminal width.
    pub viewport_width: u16,
    /// Last rendered terminal height.
    pub viewport_height: u16,
    /// Width in cells available for prompt text on the last frame.
    pub prompt_wrap_width: u16,
    /// Previously submitted prompts for `↑`/`↓` recall.
    pub input_history: Vec<String>,
    /// The picture on Home, the same for a whole run.
    pub scene: HomeScene,
    /// Number of session rows drawn on Home.
    pub home_rows: usize,
    /// Command palette / search query string.
    pub query: String,
    /// Selected row index inside lists and dialogs.
    pub selected: usize,
    /// How far into the lists of providers and models the user is.
    pub pick: Pick,
    /// Sub-tab index (Onboarding step, Settings section).
    pub tab: usize,
    /// The open search in the session.
    pub find: Option<Find>,
    /// Optional status toast `(label, sub, is_error)`.
    pub toast: Option<(String, Option<String>, bool)>,
    /// Whether the diff viewer shows two columns.
    pub split_diff: bool,
    /// Rows at which a hunk starts in the file the viewer shows, from the last frame.
    pub diff_hunks: Vec<usize>,
    /// The skills of the folder new sessions start in, as `/name` and what each is for.
    pub skills: Vec<(String, String)>,
    /// Loaded model catalog for picker and cost calculations.
    pub catalog: Catalog,
    /// What the model on screen lets the user choose, once it was looked up.
    choice: Option<models::Choice>,
    /// Saved sessions, the last used first.
    pub sessions: Vec<SavedSession>,
    /// Whether the saved sessions have been read yet.
    pub sessions_read: bool,
    /// Seconds since 1970, or 0 when the time is not known.
    pub now_unix: u64,
    /// Seconds the local time is ahead of UTC.
    pub utc_offset: i64,
    /// The folder and model new sessions start with.
    pub start: (String, ModelId),
    /// Click targets collected during the latest render pass.
    pub hits: Vec<HitTarget>,
    /// Set true when the user requests exit.
    pub should_quit: bool,
    /// Whether a background server runs the sessions, so they can outlive this window.
    pub background: bool,
    /// The picked choice of [`Screen::Quit`].
    pub leaving: Leaving,
    /// How many sessions were kept running when ez quit.
    pub kept_running: usize,
    /// Last command invoked via key/palette/click (useful for tests).
    pub last_command: Option<CommandId>,
    /// Doctor check rows `(group, name, status, detail)`.
    pub doctor_rows: Vec<(String, String, &'static str, String)>,
    /// What Enter does with a message while a turn runs.
    pub while_working: WhileWorking,
    /// Whether Build and Auto run commands in the sandbox.
    pub sandbox: bool,
    /// How hard the model is asked to think.
    pub effort: Effort,
    /// Whether first-run onboarding has been completed.
    pub onboarded: bool,
    /// Chosen style for each terminal element.
    pub styles: StyleChoices,
    /// Masked API key input buffer on the Login screen.
    pub login_input: String,
    /// How many keys a provider was asked about since ez started.
    pub keys_checked: u64,
    /// Whether a session waits for that key.
    pub key_awaited: bool,
    /// Pending side-effect actions drained by the terminal event loop.
    pub pending_actions: Vec<UiAction>,
}

impl AppState {
    /// Creates an initial state ready to render on the chosen starting screen.
    pub fn new(screen: Screen, cwd: impl AsRef<str>, model: ModelId) -> Self {
        Self {
            view: SessionView::new(cwd.as_ref().to_owned(), model.clone(), PermissionMode::Build),
            tabs: Tabs::default(),
            mode_menu: None,
            default_mode: PermissionMode::Build,
            screen,
            back: Vec::new(),
            setup_return: None,
            page_scroll: 0,
            queue_focus: None,
            look: Look::Void,
            motion: Motion::Full,
            layout_mode: LayoutMode::Auto,
            mouse_enabled: true,
            timestamps: true,
            quit_armed_ms: None,
            delete_asked: None,
            escaped_ms: None,
            panels: Panels::default(),
            own_model: None,
            provider_configs: BTreeMap::new(),
            connect: None,
            tick_ms: 0,
            viewport_width: 80,
            viewport_height: 24,
            prompt_wrap_width: 68,
            input_history: Vec::new(),
            scene: HomeScene::default(),
            home_rows: 0,
            query: String::new(),
            selected: 0,
            pick: Pick::default(),
            tab: 0,
            find: None,
            toast: None,
            split_diff: false,
            diff_hunks: Vec::new(),
            skills: Vec::new(),
            catalog: Catalog::builtin(),
            choice: None,
            sessions: Vec::new(),
            sessions_read: false,
            now_unix: 0,
            utc_offset: 0,
            start: (cwd.as_ref().to_owned(), model.clone()),
            hits: Vec::new(),
            should_quit: false,
            background: false,
            leaving: Leaving::Stay,
            kept_running: 0,
            last_command: None,
            doctor_rows: Vec::new(),
            while_working: WhileWorking::Queue,
            sandbox: true,
            effort: Effort::Medium,
            onboarded: false,
            styles: StyleChoices::default(),
            login_input: String::new(),
            keys_checked: 0,
            key_awaited: false,
            pending_actions: Vec::new(),
        }
    }

    /// Whether something on screen shows work going on.
    pub fn is_working(&self) -> bool {
        self.screen == Screen::Loaders || self.sessions_open().any(SessionView::is_busy)
    }

    /// Whether the turning cube of the first run is on screen.
    pub fn shows_object(&self) -> bool {
        self.screen == Screen::Onboarding && self.motion == Motion::Full
    }

    /// Whether the moving scene of Home is on screen.
    pub fn shows_scene(&self) -> bool {
        let home = self.screen == Screen::Home || (self.screen == Screen::Session && self.view.is_empty());
        home && self.motion == Motion::Full
    }

    /// Asks the session on screen to do something.
    pub fn tell(&mut self, action: SessionAction) {
        if matches!(
            action,
            SessionAction::Prompt(_) | SessionAction::Run(_) | SessionAction::Retry | SessionAction::Compact
        ) {
            // Busy from now on, so what is typed before the first event arrives is queued and not lost.
            self.view.member_state = MemberState::Thinking;
        }
        self.push_action(UiAction::Session(self.view.id.clone(), action));
    }

    /// Changes what the session on screen may do without asking.
    pub fn set_mode(&mut self, mode: PermissionMode) {
        self.mode_menu = None;
        self.view.mode = mode;
        if self.view.pending_approval.is_some() {
            // The host looks at the call again, and asks again when the new mode does.
            self.view.close_approval(self.tick_ms);
        }
        self.tell(SessionAction::SetMode(mode));
    }

    /// Puts text on the clipboard and says so.
    pub fn copy(&mut self, text: String) {
        let lines = text.lines().count();
        let what = if lines == 1 {
            "1 line".to_owned()
        } else {
            format!("{lines} lines")
        };
        self.toast = Some(("copied".to_owned(), Some(what), false));
        self.push_action(UiAction::Copy(text));
    }

    /// Queues a `UiAction` for the host worker to execute.
    pub fn push_action(&mut self, action: UiAction) {
        self.pending_actions.push(action);
    }
}
