//! Screen-specific interactive key actions emitting `UiAction` commands.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::Setting;
use ez_models::local_address;
use ez_protocol::ModelId;

use crate::commands::CommandId;
use crate::modes::{self, MODES};
use crate::preferences::PREFERENCES;
use crate::screens::login::provider_label;
use crate::screens::onboarding::{LOOKS, MOTIONS, Step};
use crate::store::input_buf::delete_last_word;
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
    ("lmstudio", "local (no key)"),
];

/// Handles interactive screen keys before falling through to prompt typing.
/// Returns `true` when the key event was consumed.
pub fn handle_screen_key(state: &mut AppState, key: KeyEvent) -> bool {
    match (state.screen, key.code) {
        (Screen::Keys, KeyCode::Tab) => {
            state.tab = (state.tab + 1) % 2;
            state.query.clear();
            state.page_scroll = 0;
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
        // The prompt is hidden here, and what is typed may be a key.
        (Screen::Login, KeyCode::Char(_) | KeyCode::Backspace) => true,
        (Screen::Login, KeyCode::Enter) => {
            let providers = state.providers();
            let picked = providers.get(state.selected).map(|(name, _)| name.as_str());
            if let Some(name) = picked.filter(|name| local_address(name).is_some()) {
                state.toast = Some((
                    format!("{} runs locally", provider_label(name)),
                    Some("no key needed".to_owned()),
                    false,
                ));
            } else {
                state.close_login();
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
        (Screen::Home, KeyCode::Enter) if state.view.input.is_empty() && state.home_rows > 0 => {
            activate_session_resume(state);
            true
        }
        _ => false,
    }
}

/// Takes what is picked in a step of setup, and goes on to the next one.
pub fn advance_onboarding(state: &mut AppState) {
    match Step::at(state.tab) {
        Step::Look => state.look = LOOKS[state.selected % LOOKS.len()],
        Step::Model => {
            if let Some(set) = state.catalog.sets().get(state.selected) {
                let Some(model) = set.primary.clone() else {
                    return needs_local_model(state);
                };
                apply_model_switch(state, model);
            }
        }
        Step::Permissions => {
            state.view.mode = MODES[state.selected % MODES.len()].mode;
            state.default_mode = state.view.mode;
        }
        Step::Motion => state.motion = MOTIONS[state.selected % MOTIONS.len()],
        Step::Ready => {
            state.onboarded = true;
            state.push_action(UiAction::Save(vec![
                Setting::Look(state.look),
                Setting::Model(state.view.model.clone()),
                Setting::Mode(state.view.mode),
                Setting::Motion(state.motion),
                Setting::Onboarded(true),
            ]));
            state.open_screen(Screen::Home);
            state.selected = 0;
            return;
        }
    }
    open_setup_step(state, state.tab + 1);
}

/// Opens a step of setup with the present choice picked, so Enter all the way through changes nothing.
pub fn open_setup_step(state: &mut AppState, step: usize) {
    state.tab = step.min(Step::ALL.len() - 1);
    state.selected = match Step::at(state.tab) {
        Step::Look => LOOKS.iter().position(|look| *look == state.look).unwrap_or(0),
        // Which model, and whether to pay, is not for ez to suggest: the step rests on "Pick later".
        Step::Model => state.catalog.sets().len(),
        Step::Permissions => modes::index_of(state.default_mode),
        Step::Motion => MOTIONS.iter().position(|motion| *motion == state.motion).unwrap_or(0),
        Step::Ready => 0,
    };
}

/// The saved sessions that fit what is written in the search field, by their place in the list.
pub fn found_sessions(state: &AppState) -> Vec<usize> {
    let needle = state.query.trim().to_lowercase();
    let fits = |saved: &SavedSession| {
        let texts = [&saved.id, &saved.title, &saved.model, &saved.folder];
        needle.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&needle))
    };
    let numbered = state.sessions.iter().enumerate();
    numbered
        .filter(|(_, saved)| fits(saved))
        .map(|(index, _)| index)
        .collect()
}

/// The picked session of the Sessions screen.
fn picked_session(state: &AppState) -> Option<&SavedSession> {
    let found = found_sessions(state);
    let picked = state.selected.min(found.len().saturating_sub(1));
    state.sessions.get(*found.get(picked)?)
}

pub(super) fn handle_login_edit(state: &mut AppState, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let plain = key.modifiers - KeyModifiers::SHIFT == KeyModifiers::NONE;
    match (ctrl, key.code) {
        (true, KeyCode::Char('u')) => state.login_input.clear(),
        (true, KeyCode::Char('w')) => delete_last_word(&mut state.login_input),
        (true, KeyCode::Char('a' | 'e' | 'v'))
        | (false, KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End) => {}
        (_, KeyCode::Esc) | (true, KeyCode::Char('c')) => {
            state.close_login();
            state.key_awaited = false;
        }
        (_, KeyCode::Enter) => save_login_key(state),
        (_, KeyCode::Backspace) => {
            state.login_input.pop();
        }
        (false, KeyCode::Char(ch)) if plain => state.login_input.push(ch),
        _ => {}
    }
}

fn save_login_key(state: &mut AppState) {
    let Some(provider) = state.providers().get(state.selected).map(|(name, _)| name.clone()) else {
        state.close_login();
        return;
    };
    let secret = state.login_input.trim().to_owned();
    state.close_login();
    if secret.is_empty() {
        return;
    }
    state.push_action(UiAction::SaveKey {
        provider: provider.clone(),
        key: secret,
    });
    state.toast = Some((format!("saving {provider} key"), Some("OS keychain".to_owned()), false));
    if std::mem::take(&mut state.key_awaited) {
        state.open_screen(Screen::Session);
    }
}

pub(super) fn handle_session_alt(state: &mut AppState, key: KeyEvent) -> bool {
    let Some(id) = picked_session(state).map(|saved| saved.id.clone()) else {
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
                delete_when_sure(state, id);
            }
            true
        }
        _ => false,
    }
}

pub(super) fn toggle_setting(state: &mut AppState) {
    let Some(preference) = PREFERENCES.get(state.selected) else {
        if let Some(element) = ELEMENTS.get(state.selected - PREFERENCES.len()) {
            element.cycle(&mut state.styles);
        }
        save_setting(state, Setting::Styles(state.styles.clone()));
        return;
    };
    let before = state.effort;
    let setting = (preference.change)(state);
    if matches!(setting, Setting::Effort(_)) && state.effort == before {
        return;
    }
    save_setting(state, setting);
}

fn save_setting(state: &mut AppState, setting: Setting) {
    state.push_action(UiAction::Save(vec![setting]));
    state.toast = Some(("settings saved".to_owned(), Some("config.jsonc".to_owned()), false));
}

pub(super) fn activate_model_selection(state: &mut AppState) {
    let picked = match state.tab % 3 {
        0 => match state.catalog.sets().get(state.selected) {
            Some(set) if set.primary.is_none() => return needs_local_model(state),
            set => set.and_then(|set| set.primary.clone()),
        },
        1 => state.models_found().get(state.selected).map(|entry| entry.model_id()),
        _ => {
            state.open_screen(Screen::Login);
            return;
        }
    };
    if let Some(model) = picked {
        apply_model_switch(state, model);
        state.query.clear();
        state.open_screen(Screen::Session);
    }
}

fn needs_local_model(state: &mut AppState) {
    let hint = "Local only needs Ollama or LM Studio running";
    state.toast = Some(("no local models".to_owned(), Some(hint.to_owned()), false));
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
    let before = std::mem::replace(&mut state.view.model, next.clone());
    state.view.switched_from.get_or_insert(before);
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
    state.open_screen(Screen::Session);
}

fn activate_session_resume(state: &mut AppState) {
    if let Some(id) = picked_session(state).map(|saved| saved.id.clone()) {
        state.open_session(&id);
    }
}

/// Asks before a session is gone for good: the first time says so, the second time deletes it.
fn delete_when_sure(state: &mut AppState, id: String) {
    const SURE_MS: u64 = 5_000;
    let asked = state
        .delete_asked
        .take()
        .is_some_and(|(asked, at)| asked == id && state.tick_ms.saturating_sub(at) <= SURE_MS);
    if asked {
        state.push_action(UiAction::DeleteSession(id));
        return;
    }
    let hint = Some("again to delete it; this cannot be undone".to_owned());
    state.toast = Some(("delete this session?".to_owned(), hint, true));
    state.delete_asked = Some((id, state.tick_ms));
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
