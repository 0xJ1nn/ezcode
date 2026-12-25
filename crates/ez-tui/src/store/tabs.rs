//! The open sessions, one per tab. The one on screen is `AppState::view`; the rest wait here.

use crate::store::{AppState, Screen, SessionView};

/// The sessions behind the one on screen, in tab order.
#[derive(Debug, Clone, Default)]
pub struct Tabs {
    /// Sessions left of the open tab.
    before: Vec<SessionView>,
    /// Sessions right of it.
    after: Vec<SessionView>,
}

impl Tabs {
    /// Position of the open tab, counting from 0.
    pub fn current(&self) -> usize {
        self.before.len()
    }

    pub(super) fn hidden_mut(&mut self) -> impl Iterator<Item = &mut SessionView> {
        self.before.iter_mut().chain(&mut self.after)
    }

    /// Removes a hidden session with this id.
    pub(super) fn remove(&mut self, id: &str) -> Option<SessionView> {
        if let Some(at) = self.before.iter().position(|view| view.id == id) {
            return Some(self.before.remove(at));
        }
        let at = self.after.iter().position(|view| view.id == id)?;
        Some(self.after.remove(at))
    }
}

impl AppState {
    /// Every open session in tab order.
    pub fn sessions_open(&self) -> impl Iterator<Item = &SessionView> {
        let tabs = &self.tabs;
        tabs.before.iter().chain(std::iter::once(&self.view)).chain(&tabs.after)
    }

    /// The open session with this id, on screen or not.
    pub fn session_mut(&mut self, id: &str) -> Option<&mut SessionView> {
        if self.view.id == id {
            return Some(&mut self.view);
        }
        self.tabs.hidden_mut().find(|view| view.id == id)
    }

    /// Puts another tab on screen. An index past the last tab changes nothing.
    pub fn show_tab(&mut self, index: usize) {
        while index < self.tabs.current() {
            let Some(left) = self.tabs.before.pop() else { break };
            let shown = std::mem::replace(&mut self.view, left);
            self.tabs.after.insert(0, shown);
        }
        while index > self.tabs.current() && index <= self.tabs.current() + self.tabs.after.len() {
            let right = self.tabs.after.remove(0);
            let shown = std::mem::replace(&mut self.view, right);
            self.tabs.before.push(shown);
        }
        self.view.done_unseen = false;
        self.queue_focus = None;
    }

    /// Moves to the next open tab, wrapping around. Does nothing with only one tab.
    pub fn next_tab(&mut self) {
        self.cycle_tab(1);
    }

    /// Moves to the previous open tab, wrapping around. Does nothing with only one tab.
    pub fn previous_tab(&mut self) {
        self.cycle_tab(-1);
    }

    fn cycle_tab(&mut self, step: isize) {
        let count = self.sessions_open().count();
        if count < 2 {
            return;
        }
        let current = self.tabs.current() as isize;
        let next = (current + step + count as isize) as usize % count;
        self.show_tab(next);
        self.open_screen(Screen::Session);
    }

    /// Opens a session in a new last tab and shows it. A tab nobody has used is taken over.
    pub fn open_tab(&mut self, view: SessionView) {
        if self.view.is_empty() && self.view.input.is_empty() {
            self.view = view;
            self.queue_focus = None;
            return;
        }
        self.tabs.after.push(view);
        self.show_tab(self.tabs.current() + self.tabs.after.len());
    }

    /// Closes the tab on screen and shows its neighbour. Returns the closed session, or `None` when it
    /// was the only tab.
    pub fn close_tab(&mut self) -> Option<SessionView> {
        let next = if self.tabs.after.is_empty() {
            self.tabs.before.pop()?
        } else {
            self.tabs.after.remove(0)
        };
        let closed = std::mem::replace(&mut self.view, next);
        self.view.done_unseen = false;
        Some(closed)
    }
}

#[cfg(test)]
mod tests {
    use crate::store::{AppState, Screen, SessionView, TranscriptItem};
    use ez_core::PermissionMode;
    use ez_protocol::ModelId;

    fn model() -> ModelId {
        ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        }
    }

    fn view(title: &str) -> SessionView {
        let mut view = SessionView::with_id(title.to_owned(), "/work", model(), PermissionMode::Build);
        view.title = title.to_owned();
        view.transcript.push(TranscriptItem::note(title));
        view
    }

    fn three() -> AppState {
        let mut state = AppState::new(Screen::Session, "/work", model());
        for title in ["a", "b", "c"] {
            state.open_tab(view(title));
        }
        state
    }

    fn order(state: &AppState) -> (String, usize) {
        let titles = state.sessions_open().map(|view| view.title.as_str()).collect();
        (titles, state.tabs.current())
    }

    #[test]
    fn tabs_keep_their_order_whichever_is_shown() {
        let mut state = three();
        assert_eq!(order(&state), ("abc".to_owned(), 2));
        for index in [0, 2, 1, 1, 9] {
            state.show_tab(index);
            assert_eq!(order(&state).0, "abc");
        }
        assert_eq!((state.view.title.as_str(), state.tabs.current()), ("b", 1));
        assert!(state.session_mut("c").is_some_and(|view| view.title == "c"));
        assert!(state.session_mut("d").is_none());
    }

    #[test]
    fn closing_shows_the_neighbour_and_never_the_last_tab() {
        let mut state = three();
        state.show_tab(1);
        assert_eq!(state.close_tab().map(|view| view.title).as_deref(), Some("b"));
        assert_eq!((order(&state).0.as_str(), state.view.title.as_str()), ("ac", "c"));
        assert!(state.close_tab().is_some());
        assert!(state.close_tab().is_none());
        assert_eq!(order(&state), ("a".to_owned(), 0));
    }
}
