//! Opening screens, going back, and click targets.

use ratatui::layout::Rect;

use crate::store::{AppState, HitTarget, Screen};

impl AppState {
    /// Registers one clickable rectangle for pointer hit-testing.
    pub fn add_hit(&mut self, rect: Rect, target: impl Into<String>) {
        self.hits.push(HitTarget {
            rect,
            target: target.into(),
        });
    }

    /// Shows `screen`, keeping Home as the place an overlay returns to.
    pub fn open_screen(&mut self, screen: Screen) {
        match screen {
            Screen::Home | Screen::Session => self.return_screen = None,
            _ if self.screen == Screen::Home => self.return_screen = Some(Screen::Home),
            _ => {}
        }
        if matches!(screen, Screen::Home | Screen::Session) {
            self.query.clear();
        }
        if screen != Screen::Login {
            self.forget_typed_key();
        }
        self.screen = screen;
        self.page_scroll = 0;
        self.queue_focus = None;
    }

    /// Closes an overlay and goes back to where it was opened from.
    pub fn go_back(&mut self) {
        self.forget_typed_key();
        let target = self.return_screen.take().unwrap_or(Screen::Session);
        self.screen = target;
        self.query.clear();
        self.page_scroll = 0;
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
