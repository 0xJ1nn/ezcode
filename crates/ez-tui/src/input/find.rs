//! Keys of the search in a session.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::store::AppState;
use crate::store::input_buf::delete_last_word;

/// While the search is open it consumes every key so nothing reaches the prompt or stops the turn.
pub(super) fn handle_find_key(state: &mut AppState, key: KeyEvent) -> bool {
    if state.find.is_none() {
        return false;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match (ctrl, alt, key.code) {
        (true, false, KeyCode::Char('f')) | (_, _, KeyCode::Esc) => state.find = None,
        (true, false, KeyCode::Char('u')) => state.find_for(String::clear),
        (true, false, KeyCode::Char('w')) => state.find_for(delete_last_word),
        (false, false, KeyCode::Enter) => state.find_step(!key.modifiers.contains(KeyModifiers::SHIFT)),
        (false, false, KeyCode::Down) => state.find_step(true),
        (false, false, KeyCode::Up) => state.find_step(false),
        (false, false, KeyCode::Backspace | KeyCode::Delete) => state.find_for(|query| {
            query.pop();
        }),
        (false, false, KeyCode::Char(ch)) => state.find_for(|query| query.push(ch)),
        _ => {}
    }
    true
}
