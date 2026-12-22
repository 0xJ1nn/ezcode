//! Keyboard, mouse hit-testing, wheel scroll, and OSC 52 clipboard helpers.

pub mod actions;

pub use actions::osc52_sequence;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ez_protocol::MemberState;

use crate::commands::{COMMANDS, CommandId, find_slash};
use crate::input::actions::{advance_onboarding, handle_screen_key};
use crate::prompt::slash;
use crate::prompt::wrap;
use crate::store::{AppState, Screen, TranscriptItem, UiAction};

/// Handles one crossterm key event and updates `state`.
pub fn handle_key(state: &mut AppState, key: KeyEvent) {
    if state.screen == Screen::Intro {
        state.screen = Screen::QuickStart;
        return;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        handle_control_key(state, key);
        return;
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        handle_alt_key(state, key);
        return;
    }
    if handle_slash_key(state, key) {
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
        KeyCode::Home => state.input_cursor = 0,
        KeyCode::End => state.input_cursor = state.input.chars().count(),
        KeyCode::Delete => state.delete_input(),
        KeyCode::PageUp => state.scroll = state.scroll.saturating_add(8),
        KeyCode::PageDown => state.scroll = state.scroll.saturating_sub(8),
        _ if handle_screen_key(state, key) => {}
        KeyCode::Tab => state.tab = state.tab.wrapping_add(1),
        KeyCode::Char('?') if state.input.is_empty() && !is_text_filter_screen(state) => {
            state.run_command(CommandId::Keys);
        }
        KeyCode::Backspace => {
            if is_text_filter_screen(state) || state.find_open {
                state.query.pop();
            } else {
                state.backspace_input();
            }
        }
        KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => state.insert_input("\n"),
        KeyCode::Enter => handle_enter(state),
        KeyCode::Char(ch) => {
            if is_text_filter_screen(state) || state.find_open {
                state.query.push(ch);
            } else {
                state.insert_input(&ch.to_string());
            }
        }
        _ => {}
    }
}

fn handle_control_key(state: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Char('c') => state.run_command(CommandId::Quit),
        KeyCode::Char('p') => state.run_command(CommandId::Palette),
        KeyCode::Char('s') => state.run_command(CommandId::Sessions),
        KeyCode::Char('n') => state.run_command(CommandId::NewSession),
        KeyCode::Char('f') => state.run_command(CommandId::Find),
        KeyCode::Char('j') => state.insert_input("\n"),
        KeyCode::Char('a') => state.input_cursor = 0,
        KeyCode::Char('e') => state.input_cursor = state.input.chars().count(),
        KeyCode::Char('w') => state.delete_word_back(),
        KeyCode::Char('u') => state.clear_input(),
        _ => {}
    }
}

fn handle_alt_key(state: &mut AppState, key: KeyEvent) {
    let command = match key.code {
        KeyCode::Char('p') => CommandId::Models,
        KeyCode::Char('s') => CommandId::ToggleSidebar,
        KeyCode::Char('u') => CommandId::Usage,
        KeyCode::Char('x') => CommandId::Context,
        KeyCode::Char('g') => CommandId::Loaders,
        KeyCode::Char('d') => CommandId::Doctor,
        KeyCode::Char('h') => CommandId::Home,
        KeyCode::Char('l') => CommandId::Login,
        KeyCode::Char(',') => CommandId::Settings,
        _ => return,
    };
    state.run_command(command);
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
            state.slash_pick = state.slash_pick.saturating_sub(1);
            true
        }
        KeyCode::Down => {
            state.slash_pick = (state.slash_pick + 1).min(all.len().saturating_sub(1));
            true
        }
        KeyCode::Tab => {
            let Some(cmd) = all.get(state.slash_pick.min(all.len().saturating_sub(1))) else {
                return true;
            };
            state.input = cmd.slash.to_owned();
            state.input_cursor = state.input.chars().count();
            state.pastes.clear();
            state.history_idx = None;
            state.slash_pick = 0;
            state.slash_closed = false;
            true
        }
        KeyCode::Esc => {
            state.slash_closed = true;
            true
        }
        KeyCode::Enter if !key.modifiers.contains(KeyModifiers::SHIFT) => {
            let Some(cmd) = all.get(state.slash_pick.min(all.len().saturating_sub(1))) else {
                return true;
            };
            let id = cmd.id;
            state.clear_input();
            state.run_command(id);
            true
        }
        _ => false,
    }
}

fn run_backtab(state: &mut AppState) {
    if state.screen == Screen::Keys {
        state.tab = (state.tab + 1) % 2;
        state.query.clear();
        return;
    }
    state.run_command(CommandId::CycleMode);
}

fn handle_escape(state: &mut AppState) {
    if state.find_open {
        state.find_open = false;
    } else if state.screen == Screen::Session && state.member_state != MemberState::Idle {
        state.push_action(UiAction::Cancel);
        state.toast = Some(("stopping turn".to_owned(), None, false));
    } else if state.screen != Screen::Session && state.screen != Screen::Home {
        state.screen = Screen::Session;
    }
}

fn handle_up(state: &mut AppState) {
    if prompt_screen(state.screen) {
        if !state.input.is_empty() {
            let width = usize::from(state.prompt_wrap_width.max(1));
            if let Some(cursor) = wrap::move_vertical(&state.input, state.input_cursor, width, false) {
                state.input_cursor = cursor;
                return;
            }
        }
        if state.screen == Screen::Session || !state.input.is_empty() {
            state.history_prev();
            return;
        }
    }
    state.selected = state.selected.saturating_sub(1);
}

fn handle_down(state: &mut AppState) {
    if prompt_screen(state.screen) {
        if !state.input.is_empty() {
            let width = usize::from(state.prompt_wrap_width.max(1));
            if let Some(cursor) = wrap::move_vertical(&state.input, state.input_cursor, width, true) {
                state.input_cursor = cursor;
                return;
            }
        }
        if state.screen == Screen::Session || !state.input.is_empty() {
            state.history_next();
            return;
        }
    }
    state.selected = state.selected.saturating_add(1);
}

fn prompt_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Session | Screen::Home | Screen::QuickStart)
}

fn handle_enter(state: &mut AppState) {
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
        state.screen = Screen::Session;
    }
    if prompt_screen(state.screen)
        && let Some(cmd) = slash::selected(state)
    {
        let id = cmd.id;
        state.clear_input();
        state.run_command(id);
        return;
    }
    let trimmed = state.input.trim().to_owned();
    if trimmed.is_empty() {
        return;
    }
    let text = crate::prompt::paste::open(&trimmed, &state.pastes);
    state.input_history.push(text.clone());
    state.clear_input();
    if let Some(rest) = text.strip_prefix("/btw ") {
        state.btw_note = Some(rest.to_owned());
        return;
    }
    if let Some(cmd) = find_slash(&text) {
        state.run_command(cmd.id);
        return;
    }
    if state.member_state != MemberState::Idle {
        state.queued.push(text);
    } else {
        state.submitted_prompt = Some(text.clone());
        state.push_action(UiAction::SubmitPrompt(text));
        state.screen = Screen::Session;
    }
}

fn is_text_filter_screen(state: &AppState) -> bool {
    matches!(state.screen, Screen::Palette | Screen::Sessions) || (state.screen == Screen::Keys && state.tab == 0)
}

/// Handles bracketed paste events for API key entry, search queries, and the prompt buffer.
pub fn handle_paste(state: &mut AppState, text: &str) {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if state.screen == Screen::Keys && state.tab != 0 {
        return;
    }
    if state.screen == Screen::Login && state.login_editing {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        state.login_input.push_str(&single_line);
        return;
    }
    if is_text_filter_screen(state) || state.find_open {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        state.query.push_str(&single_line);
        return;
    }
    state.insert_paste(&normalized);
}

/// Handles one crossterm mouse event using registered click targets and wheel scroll.
pub fn handle_mouse(state: &mut AppState, mouse: MouseEvent) {
    if !state.mouse_enabled {
        return;
    }
    match mouse.kind {
        MouseEventKind::ScrollUp => state.scroll = state.scroll.saturating_add(3),
        MouseEventKind::ScrollDown => state.scroll = state.scroll.saturating_sub(3),
        MouseEventKind::Down(_) => {
            let Some(target) = state.hit_at(mouse.column, mouse.row).map(str::to_owned) else {
                return;
            };
            if let Some(rest) = target.strip_prefix("slash:") {
                if let Some(spec) = find_slash(rest) {
                    let id = spec.id;
                    state.clear_input();
                    state.run_command(id);
                }
                return;
            }
            if let Some(rest) = target.strip_prefix("prompt:paste:") {
                if let Ok(code) = rest.parse::<u32>()
                    && let Some(token) = char::from_u32(code)
                {
                    state.open_paste(token);
                }
                return;
            }
            if let Some(rest) = target.strip_prefix("help:tab:") {
                if let Ok(tab) = rest.parse::<usize>() {
                    state.tab = tab % 2;
                    state.query.clear();
                }
                return;
            }
            if let Some(spec) = COMMANDS.iter().find(|cmd| cmd.click_target == target) {
                state.run_command(spec.id);
                return;
            }
            handle_custom_mouse(state, &target);
        }
        _ => {}
    }
}

fn handle_custom_mouse(state: &mut AppState, target: &str) {
    if let Some(rest) = target.strip_prefix("style:") {
        if let Some((element, style)) = rest.split_once(':')
            && let (Ok(element), Ok(style)) = (element.parse::<usize>(), style.parse::<usize>())
            && let Some(element) = crate::styles::ELEMENTS.get(element)
            && element.choose(&mut state.styles, style)
        {
            let save = state.save_config_action();
            state.push_action(save);
        }
        return;
    }
    if let Some(id) = target.strip_prefix("home:session:") {
        state.push_action(UiAction::ResumeSession(id.to_owned()));
        state.screen = Screen::Session;
        return;
    }
    if let Some(rest) = target.strip_prefix("think:") {
        if let Ok(index) = rest.parse::<usize>()
            && let Some(TranscriptItem::Thinking { open, .. }) = state.transcript.get_mut(index)
        {
            *open = !*open;
        }
        return;
    }
    if target.starts_with("tab:hidden:") {
        state.run_command(CommandId::Sessions);
        return;
    }
    if let Some(rest) = target.strip_prefix("tab:") {
        if let Ok(index) = rest.parse::<usize>()
            && index != state.current_tab
            && let Some(open) = state.open_sessions.get(index)
            && !open.id.is_empty()
        {
            let id = open.id.clone();
            state.push_action(UiAction::ResumeSession(id));
            state.screen = Screen::Session;
        }
        return;
    }
    if target == "bar:mode" {
        state.permission_mode = match state.permission_mode {
            ez_core::PermissionMode::Ask => ez_core::PermissionMode::Build,
            ez_core::PermissionMode::Build => ez_core::PermissionMode::Ask,
        };
        let mode = state.permission_mode;
        state.push_action(UiAction::SetMode(mode));
        return;
    }
    if target == "bar:model" {
        state.run_command(CommandId::Models);
        return;
    }
    if target == "header:needs" {
        state.screen = Screen::Session;
        return;
    }
    match target {
        "key:back" => state.screen = Screen::Session,
        "key:stop" if state.member_state != MemberState::Idle => state.push_action(UiAction::Cancel),
        "key:send" | "key:start" => handle_enter(state),
        "key:setup" => state.screen = Screen::Onboarding,
        "key:next" => advance_onboarding(state),
        "key:rerun" => state.push_action(UiAction::RerunDoctor),
        "ctx:compact" => state.run_command(CommandId::Compact),
        "key:quit" => state.run_command(CommandId::Quit),
        _ => {}
    }
}
