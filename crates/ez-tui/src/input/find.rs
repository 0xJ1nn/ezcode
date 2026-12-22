//! Keys of the search in a session.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::store::AppState;

/// While the search is open it takes what is typed.
pub(super) fn handle_find_key(state: &mut AppState, key: KeyEvent) -> bool {
    if state.find.is_none() {
        return false;
    }
    match key.code {
        KeyCode::Esc => state.find = None,
        KeyCode::Enter => state.find_step(!key.modifiers.contains(KeyModifiers::SHIFT)),
        KeyCode::Down => state.find_step(true),
        KeyCode::Up => state.find_step(false),
        KeyCode::Backspace => state.find_for(|query| {
            query.pop();
        }),
        KeyCode::Char(ch) => state.find_for(|query| query.push(ch)),
        _ => return false,
    }
    true
}
