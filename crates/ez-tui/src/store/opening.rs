//! Opening, reopening and closing sessions.

use ez_core::Setting;
use ez_protocol::{Event, MemberState};

use crate::input::actions::open_setup_step;
use crate::store::events::Now;
use crate::store::sending::start_with;
use crate::store::{AppState, Screen, SessionView, TranscriptItem, UiAction};

impl AppState {
    /// Starts working. The quick start has been seen, so it does not come again.
    pub fn leave_quick_start(&mut self) {
        self.screen = Screen::Session;
        self.onboarded = true;
        self.push_action(UiAction::Save(vec![Setting::Onboarded(true)]));
    }

    /// Shows an empty session in a tab of its own.
    pub fn new_session(&mut self) {
        let (cwd, model) = self.start.clone();
        let mut view = SessionView::new(cwd, model, self.default_mode);
        if view.cwd == self.view.cwd {
            view.branch.clone_from(&self.view.branch);
        }
        self.open_tab(view);
        self.screen = Screen::Session;
    }

    /// Shows a saved session: its tab when it is open, a new tab when it is not.
    pub fn open_session(&mut self, id: &str) {
        self.screen = Screen::Session;
        let open = self.sessions_open().position(|view| view.id == id);
        if let Some(index) = open {
            self.show_tab(index);
            return;
        }
        let (cwd, model) = self.start.clone();
        self.open_tab(SessionView::with_id(id.to_owned(), cwd, model, self.default_mode));
        self.push_action(UiAction::Open(id.to_owned()));
    }

    /// Closes the tab on screen. A session at work is not cut off by a click.
    pub fn close_session(&mut self) {
        if self.view.is_busy() {
            let hint = Some("stop it first with esc".to_owned());
            self.toast = Some(("still working".to_owned(), hint, true));
            return;
        }
        let closed = self.view.id.clone();
        if self.close_tab().is_none() {
            let (cwd, model) = self.start.clone();
            self.view = SessionView::new(cwd, model, self.default_mode);
            self.screen = Screen::Home;
        }
        self.push_action(UiAction::Close(closed));
    }

    /// Sends the next queued message of every session that is free, on screen or not.
    pub fn send_queued(&mut self) {
        let mut next = Vec::new();
        for view in std::iter::once(&mut self.view).chain(self.tabs.hidden_mut()) {
            if !view.is_busy() && !view.needs_you() && !view.queued.is_empty() {
                view.member_state = MemberState::Thinking;
                next.push((view.id.clone(), view.queued.remove(0)));
            }
        }
        for (id, text) in next {
            self.push_action(UiAction::Session(id, start_with(text)));
        }
    }

    /// Opens setup at its first step, with the present choices picked.
    pub fn open_setup(&mut self) {
        self.screen = Screen::Onboarding;
        open_setup_step(self, 0);
    }

    /// Fills an open tab with what the session has done before.
    pub fn replay(&mut self, id: &str, events: Vec<Event>) {
        let catalog = std::mem::take(&mut self.catalog);
        if let Some(view) = self.session_mut(id) {
            view.replay(events, &catalog);
        }
        self.catalog = catalog;
    }
}

impl SessionView {
    fn replay(&mut self, events: Vec<Event>, catalog: &ez_models::Catalog) {
        // The log does not say when each thing happened, so nothing claims a time.
        let now = Now {
            tick_ms: 0,
            at: "",
            catalog,
        };
        for event in events {
            self.apply(event, now);
        }
        // A session cut off in the middle of a turn is waiting, not working.
        self.member_state = MemberState::Idle;
        self.turn_active = false;
        for item in &mut self.transcript {
            if let TranscriptItem::Tool {
                output: output @ None,
                failed,
                ended_ms,
                ..
            } = item
            {
                *output = Some("cut off before it finished".to_owned());
                *failed = true;
                *ended_ms = Some(0);
            }
        }
    }
}
