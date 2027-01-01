//! Sending a message, now or to a turn that is running.

use ez_protocol::{SessionAction, Setting, UiAction, WhileWorking, own_command};

use crate::store::{AppState, Screen};

/// How a message reaches a turn that is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Send {
    /// After the turn.
    Queue,
    /// Before the turn's next step.
    Steer,
    /// At once: the step the turn is in stops.
    SteerNow,
}

impl Send {
    /// What Enter does, and what Alt+Enter does instead.
    pub fn by_choice(choice: WhileWorking) -> [Self; 2] {
        match choice {
            WhileWorking::Queue => [Self::Queue, Self::Steer],
            WhileWorking::Steer => [Self::Steer, Self::Queue],
        }
    }
}

impl AppState {
    /// Sends a message to the session on screen. `how` matters only while a turn runs.
    pub fn send(&mut self, text: String, how: Send) {
        if own_command(&text).is_none() && self.needs_model(&text) {
            return;
        }
        self.open_screen(Screen::Session);
        self.view.scroll = 0;
        if !self.view.is_busy() {
            self.tell(SessionAction::from_message(text));
            return;
        }
        // A command cannot go into a running turn; it waits for its end.
        let how = if own_command(&text).is_some() { Send::Queue } else { how };
        match how {
            Send::Queue => {
                self.view.queued.push(text.clone());
                self.tell(SessionAction::Queue(text));
            }
            Send::Steer => {
                self.view.steering.push(text.clone());
                self.tell(SessionAction::Steer(text));
            }
            Send::SteerNow => {
                self.view.steering.push(text.clone());
                let now = self.tick_ms;
                if self.view.pending_approval.is_some() {
                    self.view.close_approval(now);
                }
                self.tell(SessionAction::SteerNow(text));
            }
        }
    }

    /// Sends the message the app was opened with. While ez is being set up it waits in the prompt.
    pub fn send_first(&mut self, text: &str) {
        if self.screen == Screen::Onboarding {
            self.insert_paste(text);
        } else {
            self.send(text.to_owned(), Send::Queue);
        }
    }

    /// Sends a queued message without waiting for the turn to end.
    pub fn push_queued(&mut self, index: usize, how: Send) {
        if let Some(text) = self.unqueue(index) {
            self.send(text, how);
        }
    }

    /// Takes a queued message back into the prompt. What is being written there is not thrown away.
    pub fn edit_queued(&mut self, index: usize) -> bool {
        if !self.view.input.is_empty() {
            let hint = Some("send or clear what you are writing first".to_owned());
            self.toast = Some(("the prompt is in use".to_owned(), hint, true));
            return false;
        }
        if let Some(text) = self.unqueue(index) {
            self.queue_focus = None;
            self.insert_paste(&text);
            return true;
        }
        false
    }

    /// Takes a message out of the queue.
    pub fn unqueue(&mut self, index: usize) -> Option<String> {
        if index >= self.view.queued.len() {
            return None;
        }
        let text = self.view.queued.remove(index);
        self.tell(SessionAction::Unqueue(text.clone()));
        Some(text)
    }

    /// Changes what Enter does while a turn runs, and keeps the choice.
    pub fn choose_while_working(&mut self, choice: WhileWorking) {
        self.while_working = choice;
        self.push_action(UiAction::Save(vec![Setting::WhileWorking(choice)]));
    }
}
