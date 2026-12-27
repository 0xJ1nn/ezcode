//! Moving by more than a line in dialogs, and through the questions of setup.

use crossterm::event::{KeyCode, KeyEvent};

use crate::store::{AppState, Screen};

/// Rows moved by one PageUp or PageDown press.
const PAGE: usize = 10;

/// Handles the keys that move in the open page, and says whether it was one of them.
pub(super) fn handle_page_key(state: &mut AppState, key: KeyEvent) -> bool {
    match state.screen {
        Screen::Usage => {
            let moved = line_moved(state.page_scroll, key.code);
            state.page_scroll = moved.unwrap_or(state.page_scroll);
            moved.is_some()
        }
        Screen::Help | Screen::Models | Screen::Sessions | Screen::Rewind | Screen::Settings => {
            let moved = page_moved(state.selected, key.code);
            state.selected = moved.unwrap_or(state.selected);
            state.pick_moved |= moved.is_some();
            moved.is_some()
        }
        Screen::Onboarding => handle_setup_key(state, key.code),
        Screen::Home | Screen::Session | Screen::Diff | Screen::Quit | Screen::ExitRecap => false,
    }
}

fn line_moved(at: usize, code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::Up => Some(at.saturating_sub(1)),
        KeyCode::Down => Some(at.saturating_add(1)),
        _ => page_moved(at, code),
    }
}

/// Where a key leads from a row. Drawing keeps it inside the list.
fn page_moved(at: usize, code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::PageUp => Some(at.saturating_sub(PAGE)),
        KeyCode::PageDown => Some(at.saturating_add(PAGE)),
        KeyCode::Home => Some(0),
        KeyCode::End => Some(usize::MAX),
        _ => None,
    }
}

fn handle_setup_key(state: &mut AppState, code: KeyCode) -> bool {
    match code {
        KeyCode::Up => state.setup_row = state.setup_row.before(),
        KeyCode::Down => state.setup_row = state.setup_row.after(),
        KeyCode::Left => state.turn_setup(false),
        KeyCode::Right => state.turn_setup(true),
        _ => return false,
    }
    true
}
