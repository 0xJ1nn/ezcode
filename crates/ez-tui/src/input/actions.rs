//! Screen-specific interactive key actions emitting `UiAction` commands.

use crossterm::event::{KeyCode, KeyEvent};
use ez_protocol::{ModelId, SavedSession, SessionAction, Setting, UiAction};

use crate::commands::CommandId;
use crate::preferences::PREFERENCES;
use crate::store::picks::PickRow;
use crate::store::{AppState, Screen};
use crate::styles::ELEMENTS;

/// Handles interactive screen keys before falling through to prompt typing.
/// Returns `true` when the key event was consumed.
pub fn handle_screen_key(state: &mut AppState, key: KeyEvent) -> bool {
    match (state.screen, key.code) {
        (Screen::Settings, KeyCode::Tab | KeyCode::Char(' ') | KeyCode::Enter) => {
            toggle_setting(state);
            true
        }
        (Screen::Settings, KeyCode::Char('r')) => {
            state.push_action(UiAction::RerunDoctor);
            true
        }
        (Screen::Models, KeyCode::Tab) => {
            state.pick_next_part();
            true
        }
        (Screen::Onboarding, KeyCode::Tab) => {
            state.setup_row = state.setup_row.after();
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
        (Screen::Usage, KeyCode::Char('c')) => {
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

/// The saved sessions that fit what is written in the search field, by their place in the list.
pub fn found_sessions(state: &AppState) -> Vec<usize> {
    let needle = state.query.trim().to_lowercase();
    let fits = |saved: &SavedSession| {
        let texts = [&saved.id, &saved.title, &saved.model, &saved.folder];
        needle.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&needle))
    };
    let numbered = state.sessions.iter().enumerate();
    let mut found: Vec<usize> = numbered
        .filter(|(_, saved)| fits(saved))
        .map(|(index, _)| index)
        .collect();
    if state.screen == Screen::Sessions {
        let is_open = |index: &usize| state.sessions_open().any(|view| view.id == state.sessions[*index].id);
        found.sort_by_key(|index| !is_open(index));
    }
    found
}

/// The picked session of the Sessions screen.
fn picked_session(state: &AppState) -> Option<&SavedSession> {
    let found = found_sessions(state);
    let picked = state.selected.min(found.len().saturating_sub(1));
    state.sessions.get(*found.get(picked)?)
}

pub(super) fn handle_session_alt(state: &mut AppState, key: KeyEvent) -> bool {
    if !matches!(key.code, KeyCode::Char('f' | 'x')) {
        return false;
    }
    let Some(id) = picked_session(state).map(|saved| saved.id.clone()) else {
        return true;
    };
    match key.code {
        KeyCode::Char('f') => state.push_action(UiAction::ForkSession(id)),
        KeyCode::Char('x') => {
            if state.sessions_open().any(|view| view.id == id) {
                let hint = Some("close its tab first".to_owned());
                state.toast = Some(("this session is open".to_owned(), hint, true));
            } else {
                delete_when_sure(state, id);
            }
        }
        _ => {}
    }
    true
}

pub(super) fn toggle_setting(state: &mut AppState) {
    let Some(preference) = PREFERENCES.get(state.selected) else {
        let Some(element) = ELEMENTS.get(state.selected - PREFERENCES.len()) else {
            let checks = state.doctor_rows.iter().filter(|check| check.2 != "info").count();
            let keyless = state.doctor_rows.iter().filter(|check| check.2 == "info").count();
            if keyless > 0 && state.selected == PREFERENCES.len() + ELEMENTS.len() + checks {
                state.run_command(CommandId::Login);
                return;
            }
            // Below the settings stand the checks of the setup.
            state.push_action(UiAction::RerunDoctor);
            return;
        };
        element.cycle(&mut state.styles);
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

/// Picks the first row that fits the search in a list with one.
pub(crate) fn pick_first_found(state: &mut AppState) {
    if state.screen == Screen::Models {
        state.pick_first();
    } else {
        state.selected = 0;
    }
}

/// Uses the picked model, or opens the form of the picked provider under its row.
pub(super) fn activate_model_selection(state: &mut AppState) {
    match state.picked_row() {
        Some(PickRow::Model(model) | PickRow::Written(model)) => {
            apply_model_switch(state, model);
            state.go_back();
        }
        Some(PickRow::NoModels(_)) => {
            state.toast = Some(("type the name of a model".to_owned(), None, false));
        }
        Some(PickRow::Provider(name)) if state.takes_no_key(&name) => {
            let title = state.provider_title(&name);
            let hint = Some("start it, then open this list again".to_owned());
            state.toast = Some((format!("{title} is not running"), hint, true));
        }
        Some(PickRow::Provider(name)) => {
            state.pick_moved = true;
            state.open_provider_form(&name);
        }
        Some(PickRow::NewServer) => {
            state.pick_moved = true;
            state.open_new_server();
        }
        None => {}
    }
}

/// Uses a model from now on.
pub(crate) fn apply_model_switch(state: &mut AppState, next: ModelId) {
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
