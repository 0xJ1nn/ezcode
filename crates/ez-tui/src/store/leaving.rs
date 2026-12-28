//! Quitting while sessions are running: what can be done with them, and doing it.

use ez_protocol::{SessionAction, UiAction};

use crate::store::{AppState, Screen, SessionView};

/// What the user can do with the sessions that are running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    /// Quit, and have the background server go on with them.
    KeepRunning,
    /// Quit, and stop them.
    Stop,
    /// Go back to them.
    Stay,
}

impl AppState {
    /// The open sessions that are running or wait for an answer.
    pub fn running(&self) -> impl Iterator<Item = &SessionView> {
        self.sessions_open().filter(|view| view.is_busy())
    }

    /// Quits, or first asks what to do with the sessions that are running.
    pub(super) fn ask_to_quit(&mut self) {
        if self.running().next().is_none() {
            return self.quit();
        }
        self.leaving = self.leaving_choices()[0];
        self.open_screen(Screen::Quit);
    }

    /// What there is to choose from. The first choice never stops work.
    pub fn leaving_choices(&self) -> &'static [Leaving] {
        if self.running().next().is_none() {
            &[Leaving::Stop, Leaving::Stay]
        } else if self.background {
            &[Leaving::KeepRunning, Leaving::Stop, Leaving::Stay]
        } else {
            &[Leaving::Stay, Leaving::Stop]
        }
    }

    /// The place of the picked choice. One that is no longer offered gives way to the first.
    pub fn leaving_index(&self) -> usize {
        let choices = self.leaving_choices();
        choices.iter().position(|choice| *choice == self.leaving).unwrap_or(0)
    }

    /// Does what was chosen.
    pub(crate) fn leave(&mut self, choice: Leaving) {
        match choice {
            Leaving::KeepRunning => {
                self.kept_running = self.running().count();
                self.quit();
            }
            Leaving::Stop => {
                self.stop_running();
                self.quit();
            }
            Leaving::Stay => self.go_back(),
        }
    }

    /// Stops every running session. Its queued messages become what is written in its prompt.
    fn stop_running(&mut self) {
        let views = std::iter::once(&mut self.view).chain(self.tabs.hidden_mut());
        for view in views.filter(|view| view.is_busy()) {
            let stop = UiAction::Session(view.id.clone(), SessionAction::StopAll);
            self.pending_actions.push(stop);
            // What was being written comes back first, so the queue joins it and not an old message.
            if view.history_idx.take().is_some()
                && let Some((draft, pastes)) = view.history_draft.take()
            {
                view.input = draft;
                view.pastes = pastes;
            }
            for text in view.queued.drain(..) {
                if !view.input.is_empty() {
                    view.input.push_str("\n\n");
                }
                view.input.push_str(&text);
            }
        }
    }

    fn quit(&mut self) {
        self.screen = Screen::ExitRecap;
        self.should_quit = true;
    }
}
