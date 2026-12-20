//! Keyboard, mouse hit-testing, wheel scroll, and OSC 52 clipboard helpers.

pub mod actions;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ez_protocol::MemberState;

use crate::commands::{COMMANDS, CommandId};
use crate::input::actions::{advance_onboarding, handle_screen_key};
use crate::store::{AppState, Screen, UiAction};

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
                state.input.push('\n');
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
        KeyCode::Up => state.selected = state.selected.saturating_sub(1),
        KeyCode::Down => state.selected = state.selected.saturating_add(1),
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
                state.input.pop();
            }
        }
        KeyCode::Enter => handle_enter(state),
        KeyCode::Char(ch) => {
            if is_text_filter_screen(state.screen) || state.find_open {
                state.query.push(ch);
            } else {
                state.input.push(ch);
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
    state.input.clear();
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
