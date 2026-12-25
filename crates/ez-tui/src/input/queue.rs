//! Keyboard focus for the queue dock: pick, steer, edit or drop a queued message.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::store::{AppState, Screen, Send};

/// Toggles keyboard focus on the queue dock when a turn has queued messages and the prompt is empty.
pub(super) fn toggle_focus(state: &mut AppState) {
    if state.screen != Screen::Session {
        return;
    }
    if state.queue_focus.is_some() {
        state.queue_focus = None;
        return;
    }
    if state.view.queued.is_empty() {
        return;
    }
    if !state.view.input.trim().is_empty() {
        let hint = Some("send or clear what you are writing first".to_owned());
        state.toast = Some(("the prompt is in use".to_owned(), hint, true));
        return;
    }
    state.queue_focus = Some(0);
}

/// Handles a key while the queue dock has focus, before typing reaches the prompt.
pub(super) fn handle_queue_key(state: &mut AppState, key: KeyEvent) -> bool {
    // The last message may have left the queue by itself or with a click.
    if state.view.queued.is_empty() {
        state.queue_focus = None;
    }
    if state.screen != Screen::Session || state.queue_focus.is_none() {
        return false;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT) {
        return false;
    }
    match key.code {
        KeyCode::Esc => {
            state.queue_focus = None;
        }
        KeyCode::Up => move_pick(state, false),
        KeyCode::Down => move_pick(state, true),
        KeyCode::Home => state.queue_focus = Some(0),
        KeyCode::End => state.queue_focus = Some(state.view.queued.len().saturating_sub(1)),
        KeyCode::Char('s') => act(state, QueueAction::Steer),
        KeyCode::Char('n') => act(state, QueueAction::SteerNow),
        KeyCode::Char('e') => act(state, QueueAction::Edit),
        KeyCode::Char('x') | KeyCode::Delete => act(state, QueueAction::Drop),
        _ => {}
    }
    true
}

enum QueueAction {
    Steer,
    SteerNow,
    Edit,
    Drop,
}

fn move_pick(state: &mut AppState, down: bool) {
    let len = state.view.queued.len();
    if len == 0 {
        state.queue_focus = None;
        return;
    }
    let selected = state.queue_focus.unwrap_or(0).min(len - 1);
    state.queue_focus = Some(if down {
        (selected + 1).min(len - 1)
    } else {
        selected.saturating_sub(1)
    });
}

fn act(state: &mut AppState, action: QueueAction) {
    let len = state.view.queued.len();
    if len == 0 {
        state.queue_focus = None;
        return;
    }
    let index = state.queue_focus.unwrap_or(0).min(len - 1);
    match action {
        QueueAction::Steer => state.push_queued(index, Send::Steer),
        QueueAction::SteerNow => state.push_queued(index, Send::SteerNow),
        QueueAction::Edit => {
            if state.edit_queued(index) {
                state.queue_focus = None;
                return;
            }
        }
        QueueAction::Drop => {
            let _ = state.unqueue(index);
        }
    }
    if state.view.queued.is_empty() {
        state.queue_focus = None;
    } else {
        state.queue_focus = Some(index.min(state.view.queued.len() - 1));
    }
}
