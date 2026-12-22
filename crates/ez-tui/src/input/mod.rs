//! Keyboard, mouse hit-testing, wheel scroll, and OSC 52 clipboard helpers.

pub mod actions;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ez_protocol::MemberState;

use crate::commands::{COMMANDS, CommandId};
use crate::input::actions::{advance_onboarding, handle_screen_key};
use crate::store::{AppState, Screen, TranscriptItem, UiAction};

/// Handles one crossterm key event and updates `state`.
pub fn handle_key(state: &mut AppState, key: KeyEvent) {
    if state.screen == Screen::Intro {
        state.screen = Screen::QuickStart;
        return;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('c') => {
                state.run_command(CommandId::Quit);
                return;
            }
            KeyCode::Char('p') => {
                state.run_command(CommandId::Palette);
                return;
            }
            KeyCode::Char('s') => {
                state.run_command(CommandId::Sessions);
                return;
            }
            KeyCode::Char('n') => {
                state.run_command(CommandId::NewSession);
                return;
            }
            KeyCode::Char('f') => {
                state.run_command(CommandId::Find);
                return;
            }
            KeyCode::Char('j') => {
                state.insert_input("\n");
                return;
            }
            KeyCode::Char('a') => {
                state.input_cursor = 0;
                return;
            }
            KeyCode::Char('e') => {
                state.input_cursor = state.input.chars().count();
                return;
            }
            KeyCode::Char('w') => {
                state.delete_word_back();
                return;
            }
            KeyCode::Char('u') => {
                state.clear_input();
                return;
            }
            _ => {}
        }
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        match key.code {
            KeyCode::Char('p') => {
                state.run_command(CommandId::Models);
                return;
            }
            KeyCode::Char('s') => {
                state.run_command(CommandId::ToggleSidebar);
                return;
            }
            KeyCode::Char('u') => {
                state.run_command(CommandId::Usage);
                return;
            }
            KeyCode::Char('x') => {
                state.run_command(CommandId::Context);
                return;
            }
            KeyCode::Char('g') => {
                state.run_command(CommandId::Loaders);
                return;
            }
            KeyCode::Char('d') => {
                state.run_command(CommandId::Doctor);
                return;
            }
            KeyCode::Char('h') => {
                state.run_command(CommandId::Home);
                return;
            }
            KeyCode::Char('l') => {
                state.run_command(CommandId::Login);
                return;
            }
            KeyCode::Char(',') => {
                state.run_command(CommandId::Settings);
                return;
            }
            _ => {}
        }
    }
    match key.code {
        KeyCode::F(1) => state.run_command(CommandId::Keys),
        KeyCode::F(2) => state.run_command(CommandId::Models),
        KeyCode::BackTab => state.run_command(CommandId::CycleMode),
        KeyCode::Esc => {
            if state.find_open {
                state.find_open = false;
            } else if state.screen == Screen::Session && state.member_state != MemberState::Idle {
                state.push_action(UiAction::Cancel);
                state.toast = Some(("stopping turn".to_owned(), None, false));
            } else if state.screen != Screen::Session && state.screen != Screen::Home {
                state.screen = Screen::Session;
            }
        }
        KeyCode::Up => {
            if state.screen == Screen::Session && (state.input.is_empty() || state.history_idx.is_some()) {
                state.history_prev();
            } else {
                state.selected = state.selected.saturating_sub(1);
            }
        }
        KeyCode::Down => {
            if state.screen == Screen::Session && state.history_idx.is_some() {
                state.history_next();
            } else {
                state.selected = state.selected.saturating_add(1);
            }
        }
        KeyCode::Left => state.cursor_left(),
        KeyCode::Right => state.cursor_right(),
        KeyCode::Home => state.input_cursor = 0,
        KeyCode::End => state.input_cursor = state.input.chars().count(),
        KeyCode::Delete => state.delete_input(),
        KeyCode::PageUp => state.scroll = state.scroll.saturating_add(8),
        KeyCode::PageDown => state.scroll = state.scroll.saturating_sub(8),
        _ if handle_screen_key(state, key) => {}
        KeyCode::Tab => state.tab = state.tab.wrapping_add(1),
        KeyCode::Char('?') if state.input.is_empty() && !is_text_filter_screen(state.screen) => {
            state.run_command(CommandId::Keys);
        }
        KeyCode::Backspace => {
            if is_text_filter_screen(state.screen) || state.find_open {
                state.query.pop();
            } else {
                state.backspace_input();
            }
        }
        KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => state.insert_input("\n"),
        KeyCode::Enter => handle_enter(state),
        KeyCode::Char(ch) => {
            if is_text_filter_screen(state.screen) || state.find_open {
                state.query.push(ch);
            } else {
                state.insert_input(&ch.to_string());
            }
        }
        _ => {}
    }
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
    let text = state.input.trim().to_owned();
    if text.is_empty() {
        return;
    }
    state.input_history.push(text.clone());
    state.clear_input();
    if let Some(rest) = text.strip_prefix("/btw ") {
        state.btw_note = Some(rest.to_owned());
        return;
    }
    match text.as_str() {
        "/models" => state.run_command(CommandId::Models),
        "/rewind" => state.run_command(CommandId::Rewind),
        "/sessions" => state.run_command(CommandId::Sessions),
        "/usage" => state.run_command(CommandId::Usage),
        "/context" => state.run_command(CommandId::Context),
        "/settings" => state.run_command(CommandId::Settings),
        "/loaders" => state.run_command(CommandId::Loaders),
        "/keys" => state.run_command(CommandId::Keys),
        "/doctor" => state.run_command(CommandId::Doctor),
        "/login" => state.run_command(CommandId::Login),
        "/compact" => state.run_command(CommandId::Compact),
        _ => {
            if state.member_state != MemberState::Idle {
                state.queued.push(text);
            } else {
                state.submitted_prompt = Some(text.clone());
                state.push_action(UiAction::SubmitPrompt(text));
                state.screen = Screen::Session;
            }
        }
    }
}

fn is_text_filter_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Palette | Screen::Sessions | Screen::Keys)
}

/// Handles bracketed paste events for API key entry, search queries, and the prompt buffer.
pub fn handle_paste(state: &mut AppState, text: &str) {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if state.screen == Screen::Login && state.login_editing {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        state.login_input.push_str(&single_line);
        return;
    }
    if is_text_filter_screen(state.screen) || state.find_open {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        state.query.push_str(&single_line);
        return;
    }
    state.insert_input(&normalized);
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
            if let Some(spec) = COMMANDS.iter().find(|cmd| cmd.click_target == target) {
                state.run_command(spec.id);
                return;
            }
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
            if let Some(rest) = target.strip_prefix("tab:hidden:") {
                let _ = rest;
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
            match target.as_str() {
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
        _ => {}
    }
}

/// Encodes `text` as an OSC 52 terminal clipboard escape sequence.
pub fn osc52_sequence(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        encoded.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        encoded.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        encoded.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    format!("\x1b]52;c;{encoded}\x07")
}
