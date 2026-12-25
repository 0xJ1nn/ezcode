//! Keys and clicks of the diff viewer.

use crossterm::event::{KeyCode, KeyEvent};

use crate::store::{AppState, Screen};

/// Rows a page scrolls.
const PAGE: usize = 20;

/// Handles a key in the viewer, and says whether it was one of its own.
pub(super) fn handle_diff_key(state: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Down => scroll(state, 1),
        KeyCode::Up => scroll(state, -1),
        KeyCode::PageDown | KeyCode::Char(' ') => scroll(state, PAGE as isize),
        KeyCode::PageUp => scroll(state, -(PAGE as isize)),
        KeyCode::Home => state.view.changes.top = 0,
        KeyCode::End => state.view.changes.top = usize::MAX,
        KeyCode::Char('j') => jump(state, true),
        KeyCode::Char('k') => jump(state, false),
        KeyCode::Tab => state.view.changes.next_file(),
        KeyCode::Char('a') => handle_diff_click(state, "approve"),
        KeyCode::Char('b') => handle_diff_click(state, "back"),
        KeyCode::Char('s') => handle_diff_click(state, "split"),
        _ => return false,
    }
    true
}

/// Handles a click on something of the viewer.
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

/// Moves the viewer by rows; the drawing keeps it inside the file.
pub(super) fn scroll(state: &mut AppState, rows: isize) {
    state.view.changes.top = state.view.changes.top.saturating_add_signed(rows);
}

fn jump(state: &mut AppState, down: bool) {
    let top = state.view.changes.top;
    let next = if down {
        state.diff_hunks.iter().find(|at| **at > top)
    } else {
        state.diff_hunks.iter().rev().find(|at| **at < top)
    };
    if let Some(next) = next {
        state.view.changes.top = *next;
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
