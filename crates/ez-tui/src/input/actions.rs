//! Screen-specific interactive key actions emitting `UiAction` commands.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::{ApprovalReply, LayoutMode, Look, Motion, PermissionMode};
use ez_models::{Catalog, switch_model};
use ez_protocol::ModelId;

use crate::commands::CommandId;
use crate::store::{AppState, Screen, TranscriptItem, UiAction};
use crate::styles::ELEMENTS;

/// Providers displayed on the Login and Models screens in consistent order.
pub const PROVIDERS: &[(&str, &str)] = &[
    ("anthropic", "API key"),
    ("openai", "API key"),
    ("google", "API key"),
    ("openrouter", "API key"),
    ("deepseek", "API key"),
    ("mistral", "API key"),
    ("bedrock", "AWS bearer token"),
    ("ollama", "local (no key)"),
];

/// Handles interactive screen keys before falling through to prompt typing.
/// Returns `true` when the key event was consumed.
pub fn handle_screen_key(state: &mut AppState, key: KeyEvent) -> bool {
    if state.screen == Screen::Login && state.login_editing {
        return handle_login_edit(state, key);
    }
    if state.screen == Screen::Session && state.input.is_empty() && state.pending_approval.is_some() {
        return handle_approval_key(state, key);
    }
    if key.modifiers.contains(KeyModifiers::ALT) && state.screen == Screen::Sessions {
        return handle_session_alt(state, key);
    }
    match (state.screen, key.code) {
        (Screen::Keys, KeyCode::Tab) => {
            state.tab = (state.tab + 1) % 2;
            state.query.clear();
            true
        }
        (Screen::Keys, KeyCode::Char(_) | KeyCode::Backspace) if state.tab != 0 => true,
        (Screen::Keys, KeyCode::Enter) => true,
        (Screen::Settings, KeyCode::Tab | KeyCode::Char(' ') | KeyCode::Enter) => {
            toggle_setting(state);
            true
        }
        (Screen::Doctor, KeyCode::Char('r')) => {
            state.push_action(UiAction::RerunDoctor);
            true
        }
        (Screen::Login, KeyCode::Char('k') | KeyCode::Enter) => {
            let sel = state.selected % PROVIDERS.len();
            if PROVIDERS[sel].0 == "ollama" {
                state.toast = Some((
                    "ollama runs locally".to_owned(),
                    Some("no key needed".to_owned()),
                    false,
                ));
            } else {
                state.login_input.clear();
                state.login_editing = true;
            }
            true
        }
        (Screen::Models, KeyCode::Tab) => {
            state.tab = (state.tab + 1) % 3;
            state.selected = 0;
            true
        }
        (Screen::Models, KeyCode::Enter) => {
            activate_model_selection(state);
            true
        }
        (Screen::Rewind, KeyCode::Enter) => {
            activate_rewind(state);
            true
        }
        (Screen::Sessions, KeyCode::Enter) => {
            activate_session_resume(state);
            true
        }
        (Screen::Context, KeyCode::Char('c')) => {
            state.run_command(CommandId::Compact);
            true
        }
        (Screen::Home, KeyCode::Enter) if state.input.is_empty() && !state.sessions.is_empty() => {
            activate_session_resume(state);
            true
        }
        _ => false,
    }
}

/// Applies onboarding option selection when advancing with `Enter`.
pub fn advance_onboarding(state: &mut AppState) {
    match state.tab {
        0 => {
            state.look = match state.selected % 4 {
                0 => Look::Void,
                1 => Look::Paper,
                2 => Look::Mono,
                _ => Look::Term16,
            };
        }
        1 => {
            let sets = Catalog::default_sets();
            if let Some(set) = sets.get(state.selected) {
                apply_model_switch(state, set.primary.clone());
            }
        }
        2 => {
            state.permission_mode = if state.selected.is_multiple_of(2) {
                PermissionMode::Ask
            } else {
                PermissionMode::Build
            };
        }
        3 => {
            state.motion = match state.selected % 3 {
                0 => Motion::Full,
                1 => Motion::Calm,
                _ => Motion::Off,
            };
        }
        _ => {}
    }
    state.selected = 0;
    if state.tab >= 6 {
        state.onboarded = true;
        let save = state.save_config_action();
        state.push_action(save);
        state.screen = Screen::Home;
    } else {
        state.tab += 1;
    }
}

/// Returns sessions matching `state.query` case-insensitively.
pub fn filtered_sessions(state: &AppState) -> Vec<(String, String, String, u64)> {
    let needle = state.query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return state.sessions.clone();
    }
    state
        .sessions
        .iter()
        .filter(|(id, title, model, _)| {
            id.to_ascii_lowercase().contains(&needle)
                || title.to_ascii_lowercase().contains(&needle)
                || model.to_ascii_lowercase().contains(&needle)
        })
        .cloned()
        .collect()
}

fn handle_login_edit(state: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc => {
            state.login_input.clear();
            state.login_editing = false;
        }
        KeyCode::Backspace => {
            state.login_input.pop();
        }
        KeyCode::Enter => {
            let secret = state.login_input.trim().to_owned();
            let provider = PROVIDERS[state.selected % PROVIDERS.len()].0.to_owned();
            state.login_input.clear();
            state.login_editing = false;
            if !secret.is_empty() {
                state.push_action(UiAction::SaveKey {
                    provider: provider.clone(),
                    key: secret,
                });
                state.toast = Some((format!("saving {provider} key"), Some("OS keychain".to_owned()), false));
            }
        }
        KeyCode::Char(ch) => state.login_input.push(ch),
        _ => {}
    }
    true
}

fn handle_approval_key(state: &mut AppState, key: KeyEvent) -> bool {
    let untrusted = state.pending_approval.as_ref().is_some_and(|ask| ask.untrusted);
    let reply = match key.code {
        KeyCode::Char('y') => ApprovalReply::AllowOnce,
        KeyCode::Char('a') if untrusted => {
            state.toast = Some((
                "always disabled for untrusted action".to_owned(),
                Some("press y for once or n to deny".to_owned()),
                true,
            ));
            return true;
        }
        KeyCode::Char('a') => ApprovalReply::AllowAlways,
        KeyCode::Char('n') => ApprovalReply::Deny,
        _ => return false,
    };
    state.close_approval();
    state.push_action(UiAction::Approve(reply));
    true
}

fn handle_session_alt(state: &mut AppState, key: KeyEvent) -> bool {
    let list = filtered_sessions(state);
    let Some((id, _, _, _)) = list.get(state.selected.min(list.len().saturating_sub(1))) else {
        return false;
    };
    match key.code {
        KeyCode::Char('f') => {
            state.push_action(UiAction::ForkSession(id.clone()));
            true
        }
        KeyCode::Char('x') => {
            state.push_action(UiAction::DeleteSession(id.clone()));
            true
        }
        _ => false,
    }
}

fn toggle_setting(state: &mut AppState) {
    if state.selected >= 6 {
        if let Some(element) = ELEMENTS.get(state.selected - 6) {
            element.cycle(&mut state.styles);
        }
        save_settings(state);
        return;
    }
    match state.selected {
        0 => {
            state.look = match state.look {
                Look::Void => Look::Paper,
                Look::Paper => Look::Mono,
                Look::Mono => Look::Term16,
                Look::Term16 => Look::Void,
            };
        }
        1 => {
            state.motion = match state.motion {
                Motion::Full => Motion::Calm,
                Motion::Calm => Motion::Off,
                Motion::Off => Motion::Full,
            };
        }
        2 => {
            state.layout_mode = match state.layout_mode {
                LayoutMode::Auto => LayoutMode::Compact,
                LayoutMode::Compact => LayoutMode::Wide,
                LayoutMode::Wide => LayoutMode::Auto,
            };
        }
        3 => state.mouse_enabled = !state.mouse_enabled,
        4 => state.timestamps = !state.timestamps,
        _ => {
            state.permission_mode = match state.permission_mode {
                PermissionMode::Ask => PermissionMode::Build,
                PermissionMode::Build => PermissionMode::Ask,
            };
        }
    }
    save_settings(state);
}

fn save_settings(state: &mut AppState) {
    let save = state.save_config_action();
    state.push_action(save);
    state.toast = Some(("settings saved".to_owned(), Some("config.jsonc".to_owned()), false));
}

fn activate_model_selection(state: &mut AppState) {
    let tab = state.tab % 3;
    if tab == 0 {
        let sets = Catalog::default_sets();
        if let Some(set) = sets.get(state.selected.min(sets.len().saturating_sub(1))) {
            apply_model_switch(state, set.primary.clone());
            state.screen = Screen::Session;
        }
    } else if tab == 1 {
        let items: Vec<_> = state.catalog.entries.values().collect();
        if let Some(entry) = items.get(state.selected.min(items.len().saturating_sub(1))) {
            apply_model_switch(state, entry.model_id());
            state.screen = Screen::Session;
        }
    } else {
        state.selected = (state.selected % 6).min(PROVIDERS.len().saturating_sub(1));
        state.screen = Screen::Login;
    }
}

fn apply_model_switch(state: &mut AppState, next: ModelId) {
    let notice = switch_model(&state.model, &next, state.usage.cache_read_tokens);
    state.model = next.clone();
    state.transcript.push(TranscriptItem::Notice {
        text: notice.message.clone(),
    });
    state.toast = Some((
        format!("model: {}/{}", next.provider, next.id),
        if notice.cache_reset {
            Some("prompt cache resets on next turn".to_owned())
        } else {
            Some("context kept".to_owned())
        },
        false,
    ));
    state.push_action(UiAction::SwitchModel {
        provider: next.provider,
        id: next.id,
    });
}

fn activate_rewind(state: &mut AppState) {
    let Some((turn, _)) = state.rewind_turns.iter().rev().nth(state.selected) else {
        state.screen = Screen::Session;
        return;
    };
    state.push_action(UiAction::RewindTo(*turn));
    state.screen = Screen::Session;
}

fn activate_session_resume(state: &mut AppState) {
    let list = filtered_sessions(state);
    let Some((id, _, _, _)) = list.get(state.selected.min(list.len().saturating_sub(1))) else {
        return;
    };
    state.push_action(UiAction::ResumeSession(id.clone()));
    state.screen = Screen::Session;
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
