//! Keyboard, mouse hit-testing, wheel scroll, and OSC 52 clipboard helpers.

pub mod actions;
mod answers;
mod diff;
mod find;
mod leaving;
mod pointer;

pub use actions::osc52_sequence;
pub use pointer::handle_mouse;

use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::images::{is_image, mention, words};

use crate::commands::{CommandId, find_slash};
use crate::input::actions::{advance_onboarding, handle_screen_key, handle_session_alt};
use crate::input::find::handle_find_key;
use crate::input::leaving::{handle_escape, handle_interrupt, handle_quit_key};
use crate::modes::MODES;
use crate::prompt::{self, files, slash};
use crate::store::{AppState, Screen, Send, SessionAction, UiAction};

/// Handles one crossterm key event and updates `state`.
pub fn handle_key(state: &mut AppState, key: KeyEvent) {
    if state.screen == Screen::Intro {
        state.screen = Screen::QuickStart;
        return;
    }
    if state.screen == Screen::Quit {
        handle_quit_key(state, key);
        return;
    }
    if handle_mode_menu(state, key) {
        return;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        handle_control_key(state, key);
        return;
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        // The Sessions screen has its own use for some of these.
        if state.screen != Screen::Sessions || !handle_session_alt(state, key) {
            handle_alt_key(state, key);
        }
        return;
    }
    if state.screen == Screen::Session && handle_find_key(state, key) {
        return;
    }
    if state.screen == Screen::Diff && diff::handle_diff_key(state, key) {
        return;
    }
    if handle_slash_key(state, key) || handle_file_key(state, key) {
        return;
    }
    match key.code {
        KeyCode::F(1) => state.run_command(CommandId::Keys),
        KeyCode::F(2) => state.run_command(CommandId::Models),
        KeyCode::BackTab => run_backtab(state),
        KeyCode::Esc => handle_escape(state),
        KeyCode::Up => handle_up(state),
        KeyCode::Down => handle_down(state),
        KeyCode::Left => state.cursor_left(),
        KeyCode::Right => state.cursor_right(),
        KeyCode::Home => state.view.input_cursor = 0,
        KeyCode::End => state.view.input_cursor = state.view.input.chars().count(),
        KeyCode::Delete => state.delete_input(),
        KeyCode::PageUp => state.view.scroll = state.view.scroll.saturating_add(8),
        KeyCode::PageDown => state.view.scroll = state.view.scroll.saturating_sub(8),
        _ if handle_screen_key(state, key) => {}
        KeyCode::Tab => state.tab = state.tab.wrapping_add(1),
        KeyCode::Char('?') if state.view.input.is_empty() && !is_text_filter_screen(state) => {
            state.run_command(CommandId::Keys);
        }
        KeyCode::Backspace => {
            if is_text_filter_screen(state) {
                state.query.pop();
            } else {
                state.backspace_input();
            }
        }
        KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => state.insert_input("\n"),
        KeyCode::Enter => handle_enter(state, Send::by_choice(state.while_working)[0]),
        KeyCode::Char(ch) => {
            if is_text_filter_screen(state) {
                search(state, &ch.to_string());
            } else {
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

fn handle_control_key(state: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Char('c') => handle_interrupt(state),
        KeyCode::Char('p') => state.run_command(CommandId::Palette),
        KeyCode::Char('s') => state.run_command(CommandId::Sessions),
        KeyCode::Char('n') => state.run_command(CommandId::NewSession),
        KeyCode::Char('f') => state.run_command(CommandId::Find),
        KeyCode::Char('j') => state.insert_input("\n"),
        KeyCode::Char('a') => state.view.input_cursor = 0,
        KeyCode::Char('e') => state.view.input_cursor = state.view.input.chars().count(),
        KeyCode::Char('w') => state.delete_word_back(),
        KeyCode::Char('u') => state.clear_input(),
        KeyCode::Char('g') => send_other(state, Send::SteerNow),
        KeyCode::Char('v') if prompt_screen(state.screen) => state.pending_actions.push(UiAction::PasteImage),
        _ => {}
    }
}

fn handle_alt_key(state: &mut AppState, key: KeyEvent) {
    let command = match key.code {
        KeyCode::Char('p') => CommandId::Models,
        KeyCode::Char('b') => CommandId::ToggleLeft,
        KeyCode::Char('c') => CommandId::Compact,
        KeyCode::Char('k') => CommandId::Commit,
        KeyCode::Char('v') => CommandId::Diff,
        KeyCode::Char('s') => CommandId::ToggleRight,
        KeyCode::Char('u') => CommandId::Usage,
        KeyCode::Char('x') => CommandId::Context,
        KeyCode::Char('g') => CommandId::Loaders,
        KeyCode::Char('d') => CommandId::Doctor,
        KeyCode::Char('o') => CommandId::Setup,
        KeyCode::Char('h') => CommandId::Home,
        KeyCode::Char('l') => CommandId::Login,
        KeyCode::Char('t') => CommandId::Effort,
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
        state.push_queued(0, how);
    } else {
        handle_enter(state, how);
    }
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
            state.history_idx = None;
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
fn ask_for_files(state: &mut AppState) {
    let written = files::query(&state.view.input, state.view.input_cursor);
    if prompt_screen(state.screen) && written.is_some_and(|(_, query)| query.is_empty()) {
        state.tell(SessionAction::ListFiles);
    }
}

fn handle_file_key(state: &mut AppState, key: KeyEvent) -> bool {
    if !prompt_screen(state.screen) {
        return false;
    }
    let count = files::candidates(state).len();
    if count == 0 {
        return false;
    }
    let picked = state.view.slash_pick.min(count - 1);
    match key.code {
        KeyCode::Up => state.view.slash_pick = picked.saturating_sub(1),
        KeyCode::Down => state.view.slash_pick = (picked + 1).min(count - 1),
        KeyCode::Tab | KeyCode::Enter if key.modifiers.is_empty() => files::accept(state, picked),
        KeyCode::Esc => state.view.slash_closed = true,
        _ => return false,
    }
    true
}

fn run_backtab(state: &mut AppState) {
    if state.screen == Screen::Keys {
        state.tab = (state.tab + 1) % 2;
        state.query.clear();
        return;
    }
    state.run_command(CommandId::CycleMode);
}

fn handle_up(state: &mut AppState) {
    if prompt_screen(state.screen) {
        if !state.view.input.is_empty() && prompt::move_caret(state, false) {
            return;
        }
        if state.screen == Screen::Session || !state.view.input.is_empty() {
            state.history_prev();
            return;
        }
    }
    state.selected = state.selected.saturating_sub(1);
}

fn handle_down(state: &mut AppState) {
    if prompt_screen(state.screen) {
        if !state.view.input.is_empty() && prompt::move_caret(state, true) {
            return;
        }
        if state.screen == Screen::Session || !state.view.input.is_empty() {
            state.history_next();
            return;
        }
    }
    state.selected = state.selected.saturating_add(1);
}

fn prompt_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Session | Screen::Home | Screen::QuickStart)
}

fn handle_enter(state: &mut AppState, how: Send) {
    if state.screen == Screen::Palette {
        let filtered = crate::commands::filter_commands(&state.query);
        if let Some(cmd) = filtered.get(state.selected) {
            state.run_command(cmd.id);
        }
        return;
    }
    if state.screen == Screen::Onboarding {
        advance_onboarding(state);
        return;
    }
    if state.screen == Screen::QuickStart {
        state.leave_quick_start();
    }
    if prompt_screen(state.screen)
        && let Some(cmd) = slash::selected(state)
    {
        let (name, command) = (cmd.name.to_owned(), cmd.command);
        state.choose(&name, command);
        return;
    }
    let trimmed = state.view.input.trim().to_owned();
    if trimmed.is_empty() {
        return;
    }
    if state.screen == Screen::Session && answers::answer(state, &trimmed) {
        state.clear_input();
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

fn is_text_filter_screen(state: &AppState) -> bool {
    matches!(state.screen, Screen::Palette | Screen::Sessions | Screen::Models)
        || (state.screen == Screen::Keys && state.tab == 0)
}

/// Adds to what is searched for. In the model picker that is always a model, whatever tab is open.
fn search(state: &mut AppState, text: &str) {
    if state.screen == Screen::Models && state.tab % 3 != 1 {
        state.tab = 1;
        state.selected = 0;
    }
    state.query.push_str(text);
}

/// Handles bracketed paste events for API key entry, search queries, and the prompt buffer.
pub fn handle_paste(state: &mut AppState, text: &str) {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if state.screen == Screen::Quit || (state.screen == Screen::Keys && state.tab != 0) {
        return;
    }
    if state.screen == Screen::Login && state.login_editing {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        state.login_input.push_str(&single_line);
        return;
    }
    if state.find.is_some() && state.screen == Screen::Session {
        let line = normalized.replace('\n', " ");
        state.find_for(|query| query.push_str(&line));
        return;
    }
    if is_text_filter_screen(state) {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        search(state, &single_line);
        return;
    }
    match dropped_images(&normalized) {
        Some(mentions) => state.insert_input(&mentions),
        None => state.insert_paste(&normalized),
    }
}

/// The mentions for a paste that is only paths of image files, which is what a terminal pastes for dropped files.
fn dropped_images(text: &str) -> Option<String> {
    let text = text.trim();
    let there = |path: &String| is_image(path) && Path::new(path).is_absolute() && Path::new(path).is_file();
    let unquoted = text.trim_matches(['\'', '"']).to_owned();
    let paths = if there(&unquoted) { vec![unquoted] } else { words(text) };
    let dropped = !paths.is_empty() && paths.iter().all(there);
    dropped.then(|| paths.iter().map(|path| mention(path) + " ").collect())
}
