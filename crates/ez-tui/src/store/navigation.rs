//! Opening screens, going back, and click targets.

use ratatui::layout::Rect;

use crate::store::{AppState, HitTarget, Screen};

/// How many screens the way back remembers.
const BACK_LIMIT: usize = 16;

impl AppState {
    /// Registers one clickable rectangle for pointer hit-testing.
    pub fn add_hit(&mut self, rect: Rect, target: impl Into<String>) {
        self.hits.push(HitTarget {
            rect,
            target: target.into(),
        });
    }

    /// Shows `screen`, remembering the way back unless it is Home or Session.
    pub fn open_screen(&mut self, screen: Screen) {
        if matches!(screen, Screen::Home | Screen::Session) {
            self.back.clear();
        } else if self.screen != screen {
            self.remember(self.screen);
            // Reached again from the palette, it is no longer on its own way back.
            if self.back.last() == Some(&screen) {
                self.back.pop();
            }
        }
        self.show(screen);
    }

    /// The palette is left out: it closes when its command runs.
    fn remember(&mut self, screen: Screen) {
        if screen == Screen::Help || self.back.last() == Some(&screen) {
            return;
        }
        if self.back.len() >= BACK_LIMIT {
            self.back.remove(0);
        }
        self.back.push(screen);
    }

    /// Closes an overlay and goes back to where it was opened from.
    pub fn go_back(&mut self) {
        let target = self.back.pop().unwrap_or(Screen::Session);
        self.query.clear();
        self.show(target);
        // What was picked meanwhile was a row of another list.
        if target == Screen::Models {
            self.pick_first();
        }
    }

    /// Shows a screen returned to by setup, without adding to the way back.
    pub(crate) fn return_to(&mut self, screen: Screen) {
        if self.back.last() == Some(&screen) {
            self.back.pop();
        }
        self.show(screen);
    }

    fn show(&mut self, screen: Screen) {
        let changed = self.screen != screen;
        if matches!(screen, Screen::Home | Screen::Session) {
            self.back.clear();
            self.query.clear();
        } else if changed {
            self.query.clear();
        }
        if changed {
            self.selected = 0;
        }
        if screen != Screen::Models {
            self.forget_typed_key();
        }
        self.screen = screen;
        self.page_scroll = 0;
        self.sheet_rows = 0;
        self.queue_focus = None;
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
}

#[cfg(test)]
mod tests {
    use ez_protocol::ModelId;

    use super::{super::AppState, super::Screen, BACK_LIMIT};

    fn state() -> AppState {
        let model = ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        };
        AppState::new(Screen::Session, "/work", model)
    }

    #[test]
    fn going_back_walks_each_screen_one_step_at_a_time() {
        let mut state = state();
        state.open_screen(Screen::Usage);
        state.open_screen(Screen::Settings);
        state.go_back();
        assert_eq!(state.screen, Screen::Usage);
        state.go_back();
        assert_eq!(state.screen, Screen::Session);
        assert!(state.back.is_empty());
        state.go_back();
        assert_eq!(state.screen, Screen::Session);
    }

    #[test]
    fn what_the_palette_opened_goes_back_to_the_screen_below_it() {
        let mut state = state();
        state.open_screen(Screen::Home);
        state.open_screen(Screen::Help);
        state.open_screen(Screen::Usage);
        state.go_back();
        assert_eq!(state.screen, Screen::Home);
        state.open_screen(Screen::Help);
        state.open_setup();
        assert_eq!(state.setup_return, Some(Screen::Home));
        state.open_screen(Screen::Session);
        state.open_screen(Screen::Usage);
        state.open_screen(Screen::Help);
        state.open_setup();
        state.return_to(Screen::Usage);
        state.go_back();
        assert_eq!(state.screen, Screen::Session);
    }

    #[test]
    fn the_way_back_forgets_home_and_session_and_stays_bounded() {
        let mut state = state();
        state.open_screen(Screen::Home);
        state.open_screen(Screen::Usage);
        state.open_screen(Screen::Settings);
        assert_eq!(state.back, [Screen::Home, Screen::Usage]);
        assert_eq!(state.back.first(), Some(&Screen::Home));
        state.open_screen(Screen::Session);
        assert!(state.back.is_empty());
        state.open_screen(Screen::Usage);
        state.open_screen(Screen::Usage);
        assert_eq!(state.back, [Screen::Session]);
        for _ in 0..BACK_LIMIT + 5 {
            state.open_screen(Screen::Usage);
            state.open_screen(Screen::Settings);
            state.open_screen(Screen::Sessions);
        }
        assert!(state.back.len() <= BACK_LIMIT);
        assert!(state.back.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn leaving_the_model_list_drops_what_was_typed_in_its_form() {
        let mut state = state();
        state.open_screen(Screen::Models);
        state.login_input = "typed key".to_owned();
        state.go_back();
        assert_eq!(state.screen, Screen::Session);
        assert!(state.login_input.is_empty() && state.connect.is_none());
    }
}
