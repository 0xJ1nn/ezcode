//! Setup: five questions, one per step. Every step has an answer picked, so Enter goes through.

use ez_core::{Look, PermissionMode, Setting};
use ez_models::KeyCheck;

use crate::input::actions::apply_model_switch;
use crate::input::connect::{finish_key, go_back_field, submit_field};
use crate::modes::{self, MODES, ModeSpec};
use crate::store::connect::KeyState;
use crate::store::picks::{Pick, PickRow};
use crate::store::{AppState, Screen, UiAction};

/// The looks in the order they are offered.
pub const LOOKS: [Look; 4] = [Look::Void, Look::Paper, Look::Mono, Look::Term16];

/// One question of setup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    /// The colours.
    #[default]
    Look,
    /// Which provider to use, and its key.
    Provider,
    /// Which of its models.
    Model,
    /// What ez may do without asking.
    Permissions,
    /// Done.
    Ready,
}

impl Step {
    /// Every step in order.
    pub const ALL: [Self; 5] = [Self::Look, Self::Provider, Self::Model, Self::Permissions, Self::Ready];

    /// The step at a place; past the end it is the last one.
    pub fn at(index: usize) -> Self {
        Self::ALL[index.min(Self::ALL.len() - 1)]
    }

    const fn place(self) -> usize {
        match self {
            Self::Look => 0,
            Self::Provider => 1,
            Self::Model => 2,
            Self::Permissions => 3,
            Self::Ready => 4,
        }
    }
}

impl AppState {
    /// Opens setup at its first step, with the present choices picked.
    pub fn open_setup(&mut self) {
        self.open_setup_at(Step::Look);
    }

    /// Opens setup at a step.
    pub fn open_setup_at(&mut self, step: Step) {
        let below = self.back.iter().position(|screen| *screen == Screen::Onboarding);
        let target = if self.screen == Screen::Onboarding || below.is_some() {
            // Opened from a page over setup, it still goes back to where setup was opened first.
            self.back.truncate(below.unwrap_or(self.back.len()));
            self.setup_return.unwrap_or(Screen::Home)
        } else if self.screen == Screen::Palette {
            self.back.last().copied().unwrap_or(Screen::Session)
        } else {
            self.screen
        };
        self.close_login();
        self.key_awaited = false;
        self.setup_return = Some(target);
        self.screen = Screen::Onboarding;
        self.page_scroll = 0;
        self.queue_focus = None;
        self.pick.provider = None;
        self.go_to_step(step);
        // Keys and local servers are looked for right away, so they are there when their step is.
        self.push_action(UiAction::RerunDoctor);
    }

    /// The modes setup offers. The one without a sandbox is there only for whoever has already chosen it.
    pub(crate) fn setup_modes(&self) -> Vec<ModeSpec> {
        let offered =
            |mode: &&ModeSpec| mode.mode != PermissionMode::Bypass || self.default_mode == PermissionMode::Bypass;
        MODES.iter().filter(offered).copied().collect()
    }

    /// The look on screen: in the first step the one that is picked, before it is taken.
    pub(crate) fn look_shown(&self) -> Look {
        if self.screen == Screen::Onboarding && Step::at(self.tab) == Step::Look {
            LOOKS[self.selected.min(LOOKS.len() - 1)]
        } else {
            self.look
        }
    }

    fn go_to_step(&mut self, step: Step) {
        self.query.clear();
        self.tab = step.place();
        self.pick.step = step;
        self.pick.all = false;
        match step {
            Step::Look => self.selected = LOOKS.iter().position(|look| *look == self.look).unwrap_or(0),
            Step::Provider | Step::Model => self.pick_first(),
            Step::Permissions => self.selected = modes::index_of(self.default_mode),
            Step::Ready => self.selected = 0,
        }
    }

    /// Opens the step again that was left for another page, such as the help.
    pub(super) fn resume_setup(&mut self) {
        let step = match self.pick.step {
            Step::Model if self.pick.provider.is_none() => Step::Provider,
            step => step,
        };
        self.go_to_step(step);
    }

    /// Goes on to the models of a provider.
    pub(crate) fn open_setup_model(&mut self, provider: &str) {
        self.close_login();
        self.pick.provider = Some(provider.to_owned());
        self.go_to_step(Step::Model);
    }

    /// Takes what is picked in the step, and goes on to the next one.
    pub(crate) fn advance_setup(&mut self) {
        if self.connect.is_some() {
            submit_field(self);
            return;
        }
        match Step::at(self.tab) {
            Step::Look => {
                self.look = self.look_shown();
                self.go_to_step(Step::Provider);
            }
            Step::Provider => self.take_provider(),
            Step::Model => {
                if let Some(PickRow::Model(model) | PickRow::Written(model)) = self.picked_row() {
                    apply_model_switch(self, model);
                    self.go_to_step(Step::Permissions);
                }
            }
            Step::Permissions => {
                let offered = self.setup_modes();
                self.default_mode = offered[self.selected.min(offered.len() - 1)].mode;
                self.view.mode = self.default_mode;
                self.go_to_step(Step::Ready);
            }
            Step::Ready => self.finish_setup(),
        }
    }

    fn take_provider(&mut self) {
        match self.picked_row() {
            Some(PickRow::Provider(name)) if self.connected().contains(&name) || self.takes_no_key(&name) => {
                self.open_setup_model(&name);
            }
            Some(PickRow::Provider(name)) => self.open_provider_form(&name),
            Some(PickRow::NewServer) => self.open_new_server(),
            Some(PickRow::All) => {
                self.pick.all = true;
                self.pick_first();
            }
            Some(PickRow::Model(_) | PickRow::Written(_)) | None => {}
        }
    }

    /// Goes on without taking anything. There are no models to pick from while nothing is connected.
    pub(crate) fn skip_step(&mut self) {
        self.close_login();
        match Step::at(self.tab) {
            Step::Look => self.go_to_step(Step::Provider),
            Step::Provider => match self.connected().first().cloned() {
                Some(provider) => self.open_setup_model(&provider),
                None => {
                    self.pick.provider = None;
                    self.go_to_step(Step::Permissions);
                }
            },
            Step::Model => self.go_to_step(Step::Permissions),
            Step::Permissions => self.go_to_step(Step::Ready),
            Step::Ready => {}
        }
    }

    /// Goes back: a field, a list, a step, and out of setup from the first one.
    pub(crate) fn back_in_setup(&mut self) {
        if self.connect.is_some() {
            go_back_field(self);
            return;
        }
        if self.pick_back() {
            return;
        }
        match Step::at(self.tab) {
            Step::Look => self.leave_setup(),
            Step::Provider => self.go_to_step(Step::Look),
            Step::Model => self.back_to_providers(),
            Step::Permissions if self.pick.provider.is_none() => self.go_to_step(Step::Provider),
            Step::Permissions => self.go_to_step(Step::Model),
            Step::Ready => self.go_to_step(Step::Permissions),
        }
    }

    fn back_to_providers(&mut self) {
        self.go_to_step(Step::Provider);
        if let Some(provider) = self.pick.provider.clone() {
            self.pick_provider(&provider);
        }
    }

    fn finish_setup(&mut self) {
        self.onboarded = true;
        let mut chosen = vec![Setting::Look(self.look), Setting::Mode(self.default_mode)];
        if !self.view.model.id.is_empty() {
            chosen.push(Setting::Model(self.view.model.clone()));
        }
        chosen.push(Setting::Onboarded(true));
        self.push_action(UiAction::Save(chosen));
        self.close_setup();
    }

    /// Leaves at the first step. Whoever does not want it is not shown all of it again.
    fn leave_setup(&mut self) {
        if !self.onboarded {
            self.onboarded = true;
            self.push_action(UiAction::Save(vec![Setting::Onboarded(true)]));
        }
        self.close_setup();
    }

    fn close_setup(&mut self) {
        let target = self.setup_return.take().unwrap_or(Screen::Home);
        self.key_awaited = false;
        self.query.clear();
        self.pick = Pick::default();
        self.return_to(target);
        self.pick_first();
    }

    /// Asks the provider about the key that is typed. `then_save` keeps it as soon as the provider takes it.
    pub(crate) fn check_typed_key(&mut self, then_save: bool) {
        let key = self.login_input.trim().to_owned();
        let Some(form) = self.connect.as_mut().filter(|_| !key.is_empty()) else {
            return;
        };
        self.keys_checked += 1;
        form.check = self.keys_checked;
        form.key = KeyState::Asked { then_save };
        let action = UiAction::CheckKey {
            number: form.check,
            provider: form.provider_name(),
            address: form.needs_address.then(|| form.address.trim().to_owned()),
            key,
        };
        self.push_action(action);
    }

    /// Takes what a provider said about a key, unless another key is typed by now.
    pub fn key_checked(&mut self, number: u64, said: KeyCheck) {
        let Some(form) = self.connect.as_mut().filter(|form| form.check == number) else {
            return;
        };
        let KeyState::Asked { then_save } = form.key else {
            return;
        };
        let is_good = matches!(said, KeyCheck::Works | KeyCheck::Open);
        form.key = KeyState::Said(said);
        if then_save && is_good {
            finish_key(self);
        }
    }
}
