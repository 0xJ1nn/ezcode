//! Setup: everything there is to choose at the first start, on one page. Each choice counts as soon as it is made.

use ez_protocol::{Look, PermissionMode, Setting, UiAction};

use crate::modes::{MODES, ModeSpec};
use crate::store::{AppState, Screen};

/// The looks in the order they are offered.
pub const LOOKS: [Look; 4] = [Look::Void, Look::Paper, Look::Mono, Look::Term16];

/// One question of setup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SetupRow {
    /// The colours.
    #[default]
    Look,
    /// The model, and with it the provider and its key.
    Model,
    /// What ez may do without asking.
    Permissions,
    /// Nothing more: ez opens.
    Start,
}

impl SetupRow {
    const ALL: [Self; 4] = [Self::Look, Self::Model, Self::Permissions, Self::Start];

    const fn place(self) -> usize {
        match self {
            Self::Look => 0,
            Self::Model => 1,
            Self::Permissions => 2,
            Self::Start => 3,
        }
    }

    /// The question before this one.
    pub(crate) const fn before(self) -> Self {
        Self::ALL[self.place().saturating_sub(1)]
    }

    /// The question after this one.
    pub(crate) fn after(self) -> Self {
        Self::ALL[(self.place() + 1).min(Self::ALL.len() - 1)]
    }
}

impl AppState {
    /// Opens setup with the present choices picked.
    pub fn open_setup(&mut self) {
        self.open_setup_at(SetupRow::Look);
    }

    /// Opens setup at one of its questions.
    pub fn open_setup_at(&mut self, row: SetupRow) {
        let below = self.back.iter().position(|screen| *screen == Screen::Onboarding);
        let target = if self.screen == Screen::Onboarding || below.is_some() {
            // Opened from a dialog over setup, it still goes back to where setup was opened first.
            self.back.truncate(below.unwrap_or(self.back.len()));
            self.setup_return.unwrap_or(Screen::Home)
        } else if self.screen == Screen::Help {
            self.back.last().copied().unwrap_or(Screen::Session)
        } else {
            self.screen
        };
        self.forget_typed_key();
        self.setup_return = Some(target);
        self.screen = Screen::Onboarding;
        self.setup_row = row;
        self.queue_focus = None;
        // Keys and local servers are looked for right away, so they are there when the model is picked.
        self.push_action(UiAction::RerunDoctor);
    }

    /// The modes setup offers. Plan, and the one without a sandbox, are there only for whoever has already chosen them.
    pub(crate) fn setup_modes(&self) -> Vec<ModeSpec> {
        let offered = |mode: &&ModeSpec| match mode.mode {
            PermissionMode::Ask | PermissionMode::Build | PermissionMode::Auto => true,
            PermissionMode::Plan | PermissionMode::Bypass => self.default_mode == mode.mode,
        };
        MODES.iter().filter(offered).copied().collect()
    }

    /// Uses a look from now on.
    pub(crate) fn take_look(&mut self, look: Look) {
        if self.look != look {
            self.look = look;
            self.push_action(UiAction::Save(vec![Setting::Look(look)]));
        }
    }

    /// Starts sessions in a mode from now on, and works in it now.
    pub(crate) fn take_mode(&mut self, mode: PermissionMode) {
        if self.default_mode != mode {
            self.default_mode = mode;
            self.view.mode = mode;
            self.push_action(UiAction::Save(vec![Setting::Mode(mode)]));
        }
    }

    /// Takes the choice beside the present one of the question the user is at.
    pub(crate) fn turn_setup(&mut self, forward: bool) {
        let step = |at: usize, count: usize| {
            if forward {
                (at + 1) % count
            } else {
                (at + count - 1) % count
            }
        };
        match self.setup_row {
            SetupRow::Look => {
                let at = LOOKS.iter().position(|look| *look == self.look).unwrap_or(0);
                self.take_look(LOOKS[step(at, LOOKS.len())]);
            }
            SetupRow::Permissions => {
                let modes = self.setup_modes();
                let at = modes
                    .iter()
                    .position(|spec| spec.mode == self.default_mode)
                    .unwrap_or(0);
                self.take_mode(modes[step(at, modes.len())].mode);
            }
            SetupRow::Model | SetupRow::Start => {}
        }
    }

    /// What Enter does: opens the list of models, starts ez, or goes on to the next question.
    pub(crate) fn advance_setup(&mut self) {
        match self.setup_row {
            SetupRow::Look | SetupRow::Permissions => self.setup_row = self.setup_row.after(),
            SetupRow::Model => self.open_models(),
            SetupRow::Start => self.close_setup(),
        }
    }

    /// Opens ez. Whoever leaves early is not shown setup again.
    pub(crate) fn close_setup(&mut self) {
        if !self.onboarded {
            self.onboarded = true;
            self.push_action(UiAction::Save(vec![Setting::Onboarded(true)]));
        }
        self.should_quit |= self.is_for_setup;
        let target = self.setup_return.take().unwrap_or(Screen::Home);
        self.query.clear();
        self.selected = 0;
        self.return_to(target);
    }
}
