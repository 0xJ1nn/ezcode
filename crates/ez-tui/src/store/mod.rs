//! Application state, hit targets, transcript entries, and pure reducer for `ez-tui`.

mod changes;
mod commands;
pub mod connect;
mod events;
mod find;
pub(crate) mod glide;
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
mod plan_mode;
mod rewind;
mod sending;
pub mod setup;
mod speed;
mod tabs;
mod view;
mod window_update;

pub use changes::Changes;
pub use ez_client::reading::{TodoItem, TodoStatus};
pub use find::Find;
pub use home_scene::HomeScene;
pub use item::{Mark, TranscriptItem};
pub use leaving::Leaving;
pub use sending::Send;
pub use setup::SetupRow;
pub use speed::Speed;
pub use tabs::Tabs;
pub use view::SessionView;
pub use window_update::WindowUpdate;

use std::collections::{BTreeMap, VecDeque};

use ez_models::Catalog;
use ez_protocol::{
    Effort, Look, MemberState, ModelEntry, ModelId, ModelList, Motion, PermissionMode, ProviderConfig, SavedSession,
    SessionAction, StyleChoices, TranscriptMode, UiAction, WhileWorking,
};
use ratatui::layout::Rect;

use crate::commands::CommandId;

/// Every full-screen view and dialog in v0.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Guided setup (`ez setup`).
    Onboarding,
    /// Home launcher listing running/recent sessions and prompt.
    Home,
    /// Main adaptive session workspace.
    Session,
    /// Help: every command and key in one list (`^p` / `?` / `F1`).
    Help,
    /// Every model and provider in one list, with the keys of the providers (`alt+p` / `F2`).
    Models,
    /// Saved sessions browser and search (`^s`).
    Sessions,
    /// Turn rewind preview dialog (`esc esc`).
    Rewind,
    /// What the session changed, file by file.
    Diff,
    /// What fills the context, and tokens, cache and cost.
    Usage,
    /// Every setting (`~/.config/ezcode/config.jsonc`), and whether the setup works.
    Settings,
    /// What to do with the sessions that are running, asked before ez quits.
    Quit,
    /// Plain-text exit recap printed after leaving the alternate screen.
    ExitRecap,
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
    /// The first line shown of the open dialog.
    pub page_scroll: usize,
    /// The selected queued message while the queue dock has keyboard focus.
    pub queue_focus: Option<usize>,
    /// Active colour palette look.
    pub look: Look,
    /// Motion intensity preference.
    pub motion: Motion,
    /// Whether mouse reporting is active.
    pub mouse_enabled: bool,
    /// Whether step timestamps are shown.
    pub timestamps: bool,
    /// How tool calls and details appear in the active chat.
    pub transcript: TranscriptMode,
    /// When `^c` was last pressed with nothing left to stop; pressed again soon, it quits.
    pub quit_armed_ms: Option<u64>,
    /// The session a deletion was asked for, and when.
    pub delete_asked: Option<(String, u64)>,
    /// The session tab with an unsent draft whose close was asked once, and when.
    pub close_draft_asked: Option<(String, u64)>,
    /// Sessions awaiting a clipboard image paste, in request order.
    pub paste_image_sessions: VecDeque<String>,
    /// When escape was last pressed with nothing to close; twice in a row opens rewind.
    pub escaped_ms: Option<u64>,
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
    /// Whether the user moved in the list of models, so the picked row is their choice and not only the first.
    pub(crate) pick_moved: bool,
    /// The question of setup the user is at.
    pub setup_row: SetupRow,
    /// The open search in the session.
    pub find: Option<Find>,
    /// Optional status toast `(label, sub, is_error)`.
    pub toast: Option<(String, Option<String>, bool)>,
    /// Whether the diff viewer shows two columns.
    pub split_diff: bool,
    /// The lines of the changes page, kept between frames.
    pub(crate) changes_laid: Option<crate::screens::diff::Laid>,
    /// Rows of the open dialog, which only grows while it is open.
    pub(crate) sheet_rows: u16,
    /// Where the open dialog is, and how much of it is there while it opens.
    pub(crate) dialog: Option<(Rect, f32)>,
    /// What is on its way to where it belongs.
    pub(crate) glides: glide::Glides,
    /// The skills of the folder new sessions start in, as `/name` and what each is for.
    pub skills: Vec<(String, String)>,
    /// Loaded model catalog for picker and cost calculations.
    pub catalog: ModelList,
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
    /// Whether it was opened for setup alone, so that it ends with it.
    pub is_for_setup: bool,
    /// Chosen style for each terminal element.
    pub styles: StyleChoices,
    /// The API key that is being typed, shown masked.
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
            mouse_enabled: true,
            timestamps: true,
            transcript: TranscriptMode::default(),
            quit_armed_ms: None,
            delete_asked: None,
            close_draft_asked: None,
            paste_image_sessions: VecDeque::new(),
            escaped_ms: None,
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
            pick_moved: false,
            setup_row: SetupRow::default(),
            find: None,
            toast: None,
            split_diff: false,
            changes_laid: None,
            sheet_rows: 0,
            dialog: None,
            glides: glide::Glides::default(),
            skills: Vec::new(),
            catalog: Catalog::builtin().list,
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
            is_for_setup: false,
            styles: StyleChoices::default(),
            login_input: String::new(),
            keys_checked: 0,
            key_awaited: false,
            pending_actions: Vec::new(),
        }
    }

    /// Whether something on screen shows work going on.
    pub fn is_working(&self) -> bool {
        self.sessions_open().any(SessionView::is_busy)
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
            SessionAction::Prompt(_)
                | SessionAction::Run(_)
                | SessionAction::Retry
                | SessionAction::Compact
                | SessionAction::BuildPlan(_)
                | SessionAction::Steer(_)
                | SessionAction::SteerNow(_)
        ) {
            // Busy from now on, so what is typed before the first event arrives is queued and not lost.
            self.view.member_state = MemberState::Thinking;
        }
        self.push_action(UiAction::Session(self.view.id.clone(), action));
    }

    /// Inserts a saved clipboard image mention into the session that requested the paste.
    pub fn insert_pasted_image(&mut self, mention_text: &str) {
        let target = self.paste_image_sessions.pop_front();
        match target {
            Some(id) if id != self.view.id => {
                if let Some(view) = self.session_mut(&id) {
                    let byte_idx = input_buf::char_to_byte(&view.input, view.input_cursor);
                    view.input.insert_str(byte_idx, mention_text);
                    view.input_cursor += mention_text.chars().count();
                    view.history_idx = None;
                    view.history_draft = None;
                    view.slash_pick = 0;
                    view.slash_closed = false;
                }
            }
            Some(_) | None => self.insert_input(mention_text),
        }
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
