//! Keyboard paging for scrollable pages and the loader gallery.

use crossterm::event::{KeyCode, KeyEvent};
use ez_motion::ALL;

use crate::store::{AppState, Screen};

/// Rows moved by one PageUp or PageDown press.
const PAGE: usize = 10;

/// Handles navigation keys of pages that scroll or pick a tile.
pub(super) fn handle_page_key(state: &mut AppState, key: KeyEvent) -> bool {
    match state.screen {
        Screen::Keys | Screen::Usage | Screen::Doctor => scroll_page(state, key.code),
        Screen::Loaders => handle_loader_key(state, key.code),
        Screen::Intro
        | Screen::QuickStart
        | Screen::Onboarding
        | Screen::Home
        | Screen::Session
        | Screen::Palette
        | Screen::Models
        | Screen::Login
        | Screen::Sessions
        | Screen::Rewind
        | Screen::Diff
        | Screen::Context
        | Screen::Settings
        | Screen::Quit
        | Screen::ExitRecap => false,
    }
}

fn scroll_page(state: &mut AppState, code: KeyCode) -> bool {
    match code {
        KeyCode::Up => state.page_scroll = state.page_scroll.saturating_sub(1),
        KeyCode::Down => state.page_scroll = state.page_scroll.saturating_add(1),
        KeyCode::PageUp => state.page_scroll = state.page_scroll.saturating_sub(PAGE),
        KeyCode::PageDown => state.page_scroll = state.page_scroll.saturating_add(PAGE),
        KeyCode::Home => state.page_scroll = 0,
        KeyCode::End => state.page_scroll = usize::MAX,
        _ => return false,
    }
    true
}

fn handle_loader_key(state: &mut AppState, code: KeyCode) -> bool {
    let count = ALL.len();
    if count == 0 {
        return false;
    }
    let current = state.selected.min(count - 1);
    let cols = loaders_cols(state.viewport_width);
    let next = match code {
        KeyCode::Left => current.saturating_sub(1),
        KeyCode::Right => (current + 1).min(count - 1),
        KeyCode::Up => current.saturating_sub(cols),
        KeyCode::Down => (current + cols).min(count - 1),
        KeyCode::Home => 0,
        KeyCode::End => count - 1,
        _ => return false,
    };
    state.selected = next;
    true
}

/// How many loader tiles fit across a gallery of this width.
pub(crate) fn loaders_cols(width: u16) -> usize {
    (usize::from(width.saturating_sub(2)) / 34).max(1)
}
