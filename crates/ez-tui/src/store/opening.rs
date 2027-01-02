//! Opening, reopening and closing sessions.

use ez_protocol::{Event, MemberState, SessionAction, Standing, UiAction};

use crate::prompt::paste;
use crate::store::events::Now;
use crate::store::{AppState, Screen, SessionView, TranscriptItem};

impl AppState {
    /// Shows an empty session in a tab of its own.
    pub fn new_session(&mut self) {
        let (cwd, model) = self.start.clone();
        let mut view = SessionView::new(cwd, model, self.default_mode);
        if view.cwd == self.view.cwd {
            view.branch.clone_from(&self.view.branch);
        }
        self.open_tab(view);
        self.open_screen(Screen::Session);
    }

    /// Shows a saved session: its tab when it is open, a new tab when it is not.
    pub fn open_session(&mut self, id: &str) {
        self.open_screen(Screen::Session);
        let open = self.sessions_open().position(|view| view.id == id);
        if let Some(index) = open {
            self.show_tab(index);
            return;
        }
        let (cwd, model) = self.start.clone();
        self.open_tab(SessionView::with_id(id.to_owned(), cwd, model, self.default_mode));
        self.push_action(UiAction::Open(id.to_owned()));
    }

    /// Closes the tab of a session the host could not open.
    pub fn close_unopened(&mut self, id: &str) {
        if self.view.id == id {
            if self.close_tab().is_none() {
                let (cwd, model) = self.start.clone();
                self.view = SessionView::new(cwd, model, self.default_mode);
                self.open_screen(Screen::Home);
            }
            self.queue_focus = None;
        } else {
            self.tabs.remove(id);
        }
    }

    /// Closes the tab on screen. A session at work or with an unsent draft is protected from accidental loss.
    pub fn close_session(&mut self) {
        const SURE_MS: u64 = 5_000;
        if self.view.is_busy() {
            let hint = Some("stop it first with esc".to_owned());
            self.toast = Some(("still working".to_owned(), hint, true));
            return;
        }
        if !self.view.input.trim().is_empty() {
            let id = self.view.id.clone();
            let confirmed = self
                .close_draft_asked
                .take()
                .is_some_and(|(asked, at)| asked == id && self.tick_ms.saturating_sub(at) <= SURE_MS);
            if !confirmed {
                let hint = Some("close again to discard draft".to_owned());
                self.toast = Some(("unsent draft in tab".to_owned(), hint, true));
                self.close_draft_asked = Some((id, self.tick_ms));
                return;
            }
        }
        let closed = self.view.id.clone();
        if self.close_tab().is_none() {
            let (cwd, model) = self.start.clone();
            self.view = SessionView::new(cwd, model, self.default_mode);
            self.open_screen(Screen::Home);
        }
        self.queue_focus = None;
        self.push_action(UiAction::Close(closed));
    }

    /// Tells the host what is written and not sent, so it outlives this window.
    pub fn keep_drafts(&mut self) {
        let mut changed = Vec::new();
        for view in std::iter::once(&mut self.view).chain(self.tabs.hidden_mut()) {
            let kept = view.history_idx.and(view.history_draft.as_ref());
            let (text, pastes) = match kept {
                Some((draft, pastes)) => (draft.as_str(), pastes.as_slice()),
                None => (view.input.as_str(), view.pastes.as_slice()),
            };
            if text != view.input_kept {
                view.input_kept = text.to_owned();
                changed.push(UiAction::Draft(view.id.clone(), paste::open(text, pastes)));
            }
        }
        self.pending_actions.extend(changed);
    }

    /// Opens the sessions that went on without a window, unless the user is already somewhere else.
    pub fn open_left(&mut self, ids: &[String]) {
        if self.screen == Screen::Home {
            for id in ids {
                self.open_session(id);
            }
        }
    }

    /// Fills an open tab with what the session has done before, and where it stands.
    pub fn replay(&mut self, id: &str, events: Vec<Event>, standing: Standing) {
        let catalog = std::mem::take(&mut self.catalog);
        let tick_ms = self.tick_ms;
        let mut lost = Vec::new();
        if let Some(view) = self.session_mut(id) {
            if standing.queue.is_empty() {
                // The server ended without handing its queue over, so this window's copy goes back.
                lost = std::mem::take(&mut view.queued);
            }
            view.replay(events, standing, tick_ms, &catalog);
            view.queued.extend(lost.iter().cloned());
        }
        self.catalog = catalog;
        for text in lost {
            self.push_action(UiAction::Session(id.to_owned(), SessionAction::Queue(text)));
        }
    }
}

impl SessionView {
    fn replay(&mut self, events: Vec<Event>, standing: Standing, tick_ms: u64, catalog: &ez_protocol::ModelList) {
        self.forget_session();
        // The log does not say when each thing happened, so nothing claims a time.
        let now = Now {
            tick_ms,
            at: "",
            catalog,
        };
        for event in events {
            self.apply(event, now);
        }
        self.mode = standing.mode;
        self.queued = standing.queue;
        self.pending_approval = standing.ask;
        if self.input.is_empty() && !standing.draft.is_empty() {
            self.write_draft(&standing.draft);
        }
        match standing.turn_ms {
            Some(ran) => self.turn_ran_ms = ran,
            None => self.cut_off(),
        }
    }

    /// Clears what the events of a session fill, and keeps what the user made of this tab.
    fn forget_session(&mut self) {
        let empty = Self::with_id(self.id.clone(), self.cwd.clone(), self.model.clone(), self.mode);
        let old = std::mem::replace(self, empty);
        self.branch = old.branch;
        self.input = old.input;
        self.input_kept = old.input_kept;
        self.input_cursor = old.input_cursor;
        self.history_idx = old.history_idx;
        self.history_draft = old.history_draft;
        self.pastes = old.pastes;
        self.project_files = old.project_files;
        self.skills = old.skills;
        self.scroll = old.scroll;
    }

    /// Nothing runs any more, so what was still open when the log ends was cut off.
    fn cut_off(&mut self) {
        self.member_state = MemberState::Idle;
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
        if std::mem::take(&mut self.turn_active) {
            self.key_error = false;
            self.transcript.push(TranscriptItem::Error {
                message: "this turn was cut off when ez ended".to_owned(),
                retryable: true,
            });
        }
    }
}
