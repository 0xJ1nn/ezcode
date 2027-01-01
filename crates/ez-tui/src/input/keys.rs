//! Control and Alt shortcuts that open commands or send a message another way.

use crossterm::event::{KeyCode, KeyEvent};
use ez_protocol::UiAction;

use crate::commands::CommandId;
use crate::input::leaving::handle_interrupt;
use crate::input::{handle_enter, prompt_screen, queue};
use crate::store::picks::PickRow;
use crate::store::{AppState, Screen, Send};

pub(super) fn handle_control_key(state: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Char('c') => handle_interrupt(state),
        KeyCode::Char('p') => state.run_command(CommandId::Help),
        KeyCode::Char('s') => state.run_command(CommandId::Sessions),
        KeyCode::Char('n') => state.run_command(CommandId::NewSession),
        KeyCode::Char('f') => state.run_command(CommandId::Find),
        KeyCode::Char('o') => state.run_command(CommandId::Verbose),
        KeyCode::Char('r') if state.screen == Screen::Models => state.refresh_models(),
        KeyCode::Char('l') if state.screen == Screen::Models => {
            if matches!(state.picked_row(), Some(PickRow::Provider(ref p)) if p == "openai") {
                state.start_oauth("openai");
            }
        }
        KeyCode::Char('j' | 'a' | 'e' | 'w' | 'u') if !prompt_screen(state.screen) => {}
        KeyCode::Char('j') => state.insert_input("\n"),
        KeyCode::Char('a') => state.view.input_cursor = 0,
        KeyCode::Char('e') => state.view.input_cursor = state.view.input.chars().count(),
        KeyCode::Char('w') => state.delete_word_back(),
        KeyCode::Char('u') => state.clear_input(),
        KeyCode::Char('g') => send_other(state, Send::SteerNow),
        KeyCode::Char('v') if prompt_screen(state.screen) => {
            state.paste_image_sessions.push_back(state.view.id.clone());
            state.pending_actions.push(UiAction::PasteImage);
        }
        _ => {}
    }
}

pub(super) fn handle_alt_key(state: &mut AppState, key: KeyEvent) {
    if key.code == KeyCode::Char('q') {
        queue::toggle_focus(state);
        return;
    }
    let command = match key.code {
        KeyCode::Char('p') => CommandId::Models,
        KeyCode::Char('c') => CommandId::Compact,
        KeyCode::Char('k') => CommandId::Commit,
        KeyCode::Char('v') => CommandId::Diff,
        KeyCode::Char('u') => CommandId::Usage,
        KeyCode::Char('x') => CommandId::Context,
        KeyCode::Char('d') => CommandId::Doctor,
        KeyCode::Char('o') => CommandId::Setup,
        KeyCode::Char('h') => CommandId::Home,
        KeyCode::Char('l') => CommandId::Login,
        KeyCode::Char('t') => CommandId::Effort,
        KeyCode::Char('y') => CommandId::ThinkingDisplay,
        KeyCode::Char('g') => CommandId::TranscriptMode,
        KeyCode::Left => CommandId::PreviousTab,
        KeyCode::Right => CommandId::NextTab,
        KeyCode::Char('[') => CommandId::PreviousTab,
        KeyCode::Char(']') => CommandId::NextTab,
        KeyCode::Char('w') => CommandId::CloseTab,
        KeyCode::Char(',') => CommandId::Settings,
        KeyCode::Enter => {
            send_other(state, Send::by_choice(state.while_working)[1]);
            return;
        }
        _ => return,
    };
    state.run_command(command);
}

/// Sends what is written in another way than Enter does. With nothing written, it is the first queued
/// message that goes.
fn send_other(state: &mut AppState, how: Send) {
    if !prompt_screen(state.screen) {
        return;
    }
    if state.view.input.trim().is_empty() {
        let index = state
            .queue_focus
            .unwrap_or(0)
            .min(state.view.queued.len().saturating_sub(1));
        state.push_queued(index, how);
    } else {
        handle_enter(state, how);
    }
}
