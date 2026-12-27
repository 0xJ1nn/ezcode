//! Keys and clicks of the changes page.

use crossterm::event::{KeyCode, KeyEvent};

use crate::store::{AppState, Screen};

/// Rows a page scrolls.
const PAGE: isize = 20;

/// Handles a key on the page, and says whether it was one of its own.
pub(super) fn handle_diff_key(state: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Down => state.scroll_changes(1),
        KeyCode::Up => state.scroll_changes(-1),
        KeyCode::PageDown | KeyCode::Char(' ') => state.scroll_changes(PAGE),
        KeyCode::PageUp => state.scroll_changes(-PAGE),
        KeyCode::Home => state.view.changes.show(0),
        KeyCode::End => state.scroll_changes(isize::MAX),
        KeyCode::Char('j') => state.jump_hunk(true),
        KeyCode::Char('k') => state.jump_hunk(false),
        KeyCode::Tab => state.view.changes.next_file(),
        KeyCode::Char('a') => handle_diff_click(state, "approve"),
        KeyCode::Char('b') => handle_diff_click(state, "back"),
        KeyCode::Char('s') => handle_diff_click(state, "split"),
        _ => return false,
    }
    true
}

/// Handles a click on something of the page.
pub(super) fn handle_diff_click(state: &mut AppState, target: &str) {
    match target {
        "approve" => state.view.changes.toggle_approved(),
        "next" => state.view.changes.next_file(),
        "split" => state.split_diff = !state.split_diff,
        "back" => send_back(state),
        _ => {
            if let Some(index) = target.strip_prefix("file:").and_then(|index| index.parse().ok()) {
                state.view.changes.show(index);
            }
        }
    }
}

/// Starts a message about the open file. What is already written stays in front of it.
fn send_back(state: &mut AppState) {
    let Some(path) = state.view.changes.current().map(|entry| entry.file.path.clone()) else {
        return;
    };
    state.open_screen(Screen::Session);
    let space = if state.view.input.is_empty() || state.view.input.ends_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    state.view.input_cursor = state.view.input.chars().count();
    state.insert_input(&format!("{space}In `{path}`: "));
}
