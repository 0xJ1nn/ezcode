//! Screen-specific interactive key actions emitting `UiAction` commands.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::{Look, Motion, PermissionMode, Setting};
use ez_models::Catalog;
use ez_protocol::ModelId;

use crate::commands::CommandId;
use crate::preferences::PREFERENCES;
use crate::store::{AppState, SavedSession, Screen, SessionAction, UiAction};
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
            let providers = state.providers();
            if providers.get(state.selected).is_some_and(|(name, _)| name == "ollama") {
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
            state.query.clear();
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
        (Screen::Home, KeyCode::Enter) if state.view.input.is_empty() && !state.sessions.is_empty() => {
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
            state.view.mode = if state.selected.is_multiple_of(2) {
                PermissionMode::Ask
            } else {
                PermissionMode::Build
            };
            state.default_mode = state.view.mode;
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
        state.push_action(UiAction::Save(vec![
            Setting::Look(state.look),
            Setting::Model(state.view.model.clone()),
            Setting::Mode(state.view.mode),
            Setting::Motion(state.motion),
            Setting::Onboarded(true),
        ]));
        state.screen = Screen::Home;
    } else {
        state.tab += 1;
        // The model step rests on "Pick later": which model, and whether to pay, is not for ez to suggest.
        state.selected = if state.tab == 1 {
            Catalog::default_sets().len()
        } else {
            0
        };
    }
}

/// Returns sessions matching `state.query` case-insensitively.
pub fn filtered_sessions(state: &AppState) -> Vec<SavedSession> {
    let needle = state.query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return state.sessions.clone();
    }
    state
        .sessions
        .iter()
        .filter(|saved| {
            [&saved.id, &saved.title, &saved.model, &saved.folder]
                .iter()
                .any(|text| text.to_ascii_lowercase().contains(&needle))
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
            let provider = state.providers().swap_remove(state.selected).0;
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

fn handle_session_alt(state: &mut AppState, key: KeyEvent) -> bool {
    let list = filtered_sessions(state);
    let Some(id) = list
        .get(state.selected.min(list.len().saturating_sub(1)))
        .map(|saved| saved.id.clone())
    else {
        return false;
    };
    match key.code {
        KeyCode::Char('f') => {
            state.push_action(UiAction::ForkSession(id));
            true
        }
        KeyCode::Char('x') => {
            if state.sessions_open().any(|view| view.id == id) {
                let hint = Some("close its tab first".to_owned());
                state.toast = Some(("this session is open".to_owned(), hint, true));
            } else {
                state.push_action(UiAction::DeleteSession(id));
            }
            true
        }
        _ => false,
    }
}

fn toggle_setting(state: &mut AppState) {
    let Some(preference) = PREFERENCES.get(state.selected) else {
        if let Some(element) = ELEMENTS.get(state.selected - PREFERENCES.len()) {
            element.cycle(&mut state.styles);
        }
        save_setting(state, Setting::Styles(state.styles.clone()));
        return;
    };
    let setting = (preference.change)(state);
    save_setting(state, setting);
}

fn save_setting(state: &mut AppState, setting: Setting) {
    state.push_action(UiAction::Save(vec![setting]));
    state.toast = Some(("settings saved".to_owned(), Some("config.jsonc".to_owned()), false));
}

pub(super) fn activate_model_selection(state: &mut AppState) {
    let picked = match state.tab % 3 {
        0 => Catalog::default_sets()
            .get(state.selected)
            .map(|set| set.primary.clone()),
        1 => state.models_found().get(state.selected).map(|entry| entry.model_id()),
        _ => {
            state.screen = Screen::Login;
            return;
        }
    };
    if let Some(model) = picked {
        apply_model_switch(state, model);
        state.query.clear();
        state.screen = Screen::Session;
    }
}

fn apply_model_switch(state: &mut AppState, next: ModelId) {
    if next == state.view.model {
        return;
    }
    if state.start.1.id.is_empty() {
        // The first model ever picked is the one to start with from now on.
        state.push_action(UiAction::Save(vec![Setting::Model(next.clone())]));
    }
    state.start.1 = next.clone();
    state.view.model = next.clone();
    state.tell(SessionAction::SwitchModel(next));
}

pub(super) fn activate_rewind(state: &mut AppState) {
    // The newest turn is already where the session is.
    if state.selected == 0 {
        return;
    }
    if let Some(point) = state.view.rewind_points.iter().rev().nth(state.selected) {
        let turn = point.turn;
        state.tell(SessionAction::RewindTo(turn));
    }
    state.screen = Screen::Session;
}

fn activate_session_resume(state: &mut AppState) {
    let list = filtered_sessions(state);
    if let Some(saved) = list.get(state.selected.min(list.len().saturating_sub(1))) {
        state.open_session(&saved.id);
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
