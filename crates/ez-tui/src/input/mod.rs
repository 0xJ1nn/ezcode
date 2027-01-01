//! Keyboard, mouse hit-testing, wheel scroll, and OSC 52 clipboard helpers.

pub mod actions;
mod answers;
pub(crate) mod connect;
mod diff;
mod find;
mod keys;
mod leaving;
mod pages;
mod paste;
mod pointer;
mod queue;

pub use actions::osc52_sequence;
pub use paste::handle_paste;
pub use pointer::handle_mouse;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::SessionAction;

use crate::commands::{CommandId, find_slash};
use crate::input::actions::{handle_screen_key, handle_session_alt, pick_first_found};
use crate::input::connect::handle_connect_key;
use crate::input::find::handle_find_key;
use crate::input::leaving::{handle_escape, handle_quit_key};
use crate::input::paste::{is_text_filter_screen, search};
use crate::modes::MODES;
use crate::prompt::{self, files, slash};
use crate::store::{AppState, Screen, Send};

/// Handles one crossterm key event and updates `state`.
pub fn handle_key(state: &mut AppState, key: KeyEvent) {
    if state.screen == Screen::Quit {
        handle_quit_key(state, key);
        return;
    }
    if state.connect.is_some() {
        handle_connect_key(state, key);
        return;
    }
    if handle_mode_menu(state, key) {
        return;
    }
    if queue::handle_queue_key(state, key) {
        return;
    }
    if state.screen == Screen::Session && handle_find_key(state, key) {
        return;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        keys::handle_control_key(state, key);
        return;
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        // The Sessions screen has its own use for some of these.
        if state.screen != Screen::Sessions || !handle_session_alt(state, key) {
            keys::handle_alt_key(state, key);
        }
        return;
    }
    if state.screen == Screen::Diff && diff::handle_diff_key(state, key) {
        return;
    }
    if pages::handle_page_key(state, key) {
        return;
    }
    if handle_slash_key(state, key) || handle_file_key(state, key) {
        return;
    }
    // The prompt is hidden on the other screens, so nothing there may change it.
    if !prompt_screen(state.screen) && is_prompt_key(key.code) {
        return;
    }
    match key.code {
        KeyCode::F(1) => state.run_command(CommandId::Help),
        KeyCode::F(2) => state.run_command(CommandId::Models),
        KeyCode::BackTab => run_backtab(state),
        KeyCode::Esc => handle_escape(state),
        KeyCode::Up => handle_up(state),
        KeyCode::Down => handle_down(state),
        KeyCode::Left => state.cursor_left(),
        KeyCode::Right => state.cursor_right(),
        KeyCode::Home => state.view.input_cursor = 0,
        KeyCode::End => state.view.input_cursor = state.view.input.chars().count(),
        KeyCode::Delete => {
            state.delete_input();
            ask_for_files_if_missing(state);
        }
        KeyCode::PageUp => state.view.scroll = state.view.scroll.saturating_add(8),
        KeyCode::PageDown => state.view.scroll = state.view.scroll.saturating_sub(8),
        _ if handle_screen_key(state, key) => {}
        KeyCode::Char('?') if state.view.input.is_empty() && !is_text_filter_screen(state) => {
            state.run_command(CommandId::Help);
        }
        KeyCode::Backspace => {
            if is_text_filter_screen(state) {
                state.query.pop();
                pick_first_found(state);
            } else if prompt_screen(state.screen) {
                state.backspace_input();
                ask_for_files_if_missing(state);
            }
        }
        KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) && prompt_screen(state.screen) => {
            state.insert_input("\n");
        }
        KeyCode::Enter => handle_enter(state, Send::by_choice(state.while_working)[0]),
        KeyCode::Char(ch) => {
            if is_text_filter_screen(state) {
                search(state, &ch.to_string());
            } else if prompt_screen(state.screen) {
                state.insert_input(&ch.to_string());
                ask_for_files(state);
            }
        }
        _ => {}
    }
}

/// While the mode menu is open, arrows move in it and Enter picks. Any other key closes it and does its
/// usual work.
fn handle_mode_menu(state: &mut AppState, key: KeyEvent) -> bool {
    let Some(picked) = state.mode_menu else {
        return false;
    };
    match key.code {
        KeyCode::Up => state.mode_menu = Some(picked.saturating_sub(1)),
        KeyCode::Down => state.mode_menu = Some((picked + 1).min(MODES.len() - 1)),
        KeyCode::Enter => state.set_mode(MODES[picked.min(MODES.len() - 1)].mode),
        KeyCode::Esc => state.mode_menu = None,
        _ => {
            state.mode_menu = None;
            return false;
        }
    }
    true
}

fn handle_slash_key(state: &mut AppState, key: KeyEvent) -> bool {
    if !prompt_screen(state.screen) {
        return false;
    }
    let all = slash::candidates(state);
    if all.is_empty() {
        return false;
    }
    match key.code {
        KeyCode::Up => {
            state.view.slash_pick = state.view.slash_pick.saturating_sub(1);
            true
        }
        KeyCode::Down => {
            state.view.slash_pick = (state.view.slash_pick + 1).min(all.len().saturating_sub(1));
            true
        }
        KeyCode::Tab => {
            let Some(cmd) = all.get(state.view.slash_pick.min(all.len().saturating_sub(1))) else {
                return true;
            };
            // A skill may want a word more, so there is room for it.
            let after = if cmd.command.is_some() { "" } else { " " };
            let text = format!("{}{after}", cmd.name);
            state.view.input = text;
            state.view.input_cursor = state.view.input.chars().count();
            state.view.pastes.clear();
            state.view.history_idx = None;
            state.view.history_draft = None;
            state.view.slash_pick = 0;
            state.view.slash_closed = false;
            true
        }
        KeyCode::Esc => {
            state.view.slash_closed = true;
            true
        }
        KeyCode::Enter if !key.modifiers.contains(KeyModifiers::SHIFT) => {
            let Some(cmd) = all.get(state.view.slash_pick.min(all.len().saturating_sub(1))) else {
                return true;
            };
            let (name, command) = (cmd.name.to_owned(), cmd.command);
            state.choose(&name, command);
            true
        }
        _ => false,
    }
}

/// Asks for the project's files when a file starts to be named, so the list is never an old one.
pub(super) fn ask_for_files(state: &mut AppState) {
    let written = files::query(&state.view.input, state.view.input_cursor);
    if prompt_screen(state.screen)
        && written.is_some_and(|(_, query)| query.is_empty() || state.view.project_files.is_empty())
    {
        state.tell(SessionAction::ListFiles);
    }
}

/// Asks for the project's files when the caret enters an `@word` and the list has not been loaded yet.
pub(super) fn ask_for_files_if_missing(state: &mut AppState) {
    if prompt_screen(state.screen)
        && state.view.project_files.is_empty()
        && files::query(&state.view.input, state.view.input_cursor).is_some()
    {
        state.tell(SessionAction::ListFiles);
    }
}

fn handle_file_key(state: &mut AppState, key: KeyEvent) -> bool {
    if !prompt_screen(state.screen) {
        return false;
    }
    let candidates = files::candidates(state);
    let count = candidates.len();
    if count == 0 {
        return false;
    }
    let picked = state.view.slash_pick.min(count - 1);
    let query = files::query(&state.view.input, state.view.input_cursor).map(|(_, q)| q);
    let enter_accepts = query
        .as_deref()
        .is_some_and(|q| !q.is_empty() && !state.view.project_files.iter().any(|p| p == q));
    match key.code {
        KeyCode::Up => state.view.slash_pick = picked.saturating_sub(1),
        KeyCode::Down => state.view.slash_pick = (picked + 1).min(count - 1),
        KeyCode::Tab if key.modifiers.is_empty() => files::accept(state, picked),
        KeyCode::Enter if key.modifiers.is_empty() && enter_accepts => files::accept(state, picked),
        KeyCode::Esc => state.view.slash_closed = true,
        _ => return false,
    }
    true
}

fn run_backtab(state: &mut AppState) {
    if prompt_screen(state.screen) {
        state.run_command(CommandId::CycleMode);
    }
}

fn clamp_home_selection(state: &mut AppState) {
    if state.screen == Screen::Home {
        state.selected = state.selected.min(state.home_rows.saturating_sub(1));
    }
}

fn handle_up(state: &mut AppState) {
    if prompt_screen(state.screen) {
        if !state.view.input.is_empty() && prompt::move_caret(state, false) {
            return;
        }
        if state.screen == Screen::Session || !state.view.input.is_empty() {
            state.history_prev();
            ask_for_files_if_missing(state);
            return;
        }
    }
    state.selected = state.selected.saturating_sub(1);
    state.pick_moved = true;
    clamp_home_selection(state);
}

fn handle_down(state: &mut AppState) {
    if prompt_screen(state.screen) {
        if !state.view.input.is_empty() && prompt::move_caret(state, true) {
            return;
        }
        if state.screen == Screen::Session || !state.view.input.is_empty() {
            state.history_next();
            ask_for_files_if_missing(state);
            return;
        }
    }
    state.selected = state.selected.saturating_add(1);
    state.pick_moved = true;
    clamp_home_selection(state);
}

/// Whether a key does nothing but move in the prompt or the conversation, or edit the prompt.
fn is_prompt_key(code: KeyCode) -> bool {
    use KeyCode::{Delete, End, Home, Left, PageDown, PageUp, Right};
    matches!(code, Left | Right | Home | End | Delete | PageUp | PageDown)
}

pub(super) fn prompt_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Session | Screen::Home)
}

pub(super) fn handle_enter(state: &mut AppState, how: Send) {
    if state.screen == Screen::Help {
        let found = crate::commands::filter_commands(&state.query);
        match found.get(state.selected) {
            Some(command) => state.run_command(command.id),
            // Below the commands stand keys, and one is not run from here.
            None => state.go_back(),
        }
        return;
    }
    if state.screen == Screen::Onboarding {
        state.advance_setup();
        return;
    }
    if !prompt_screen(state.screen) {
        return;
    }
    if let Some(cmd) = slash::selected(state) {
        let (name, command) = (cmd.name.to_owned(), cmd.command);
        state.choose(&name, command);
        return;
    }
    let trimmed = state.view.input.trim().to_owned();
    if trimmed.is_empty() {
        return;
    }
    if prompt_screen(state.screen) && answers::answer(state, &trimmed) {
        // An answer may have put something else there to go on with.
        if state.view.input.trim() == trimmed {
            state.clear_input();
        }
        return;
    }
    let command = state.view.input.starts_with('/');
    if command && let Some(why) = slash::refusal(state, &trimmed) {
        state.toast = Some((
            why,
            Some("to send it to the model, put a space in front".to_owned()),
            true,
        ));
        return;
    }
    let text = crate::prompt::paste::open(&trimmed, &state.view.pastes);
    state.input_history.push(text.clone());
    state.clear_input();
    state.toast = None;
    if command && let Some(cmd) = find_slash(&text) {
        state.run_command(cmd.id);
        return;
    }
    state.send(text, how);
}
