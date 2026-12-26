//! The connect form: name, address and key, one field after the other.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_models::{KeyCheck, check_address};

use crate::store::connect::{ConnectField, ConnectForm, ConnectOutcome, KeyState, ProviderRow, provider_label};
use crate::store::input_buf::delete_last_word;
use crate::store::{AppState, Screen, UiAction};

/// Opens the form of the row picked on the login screen.
pub(super) fn open_login_selected(state: &mut AppState) {
    let rows = state.provider_rows();
    if rows.is_empty() {
        return;
    }
    state.selected = state.selected.min(rows.len() - 1);
    match rows[state.selected].clone() {
        ProviderRow::NewServer => state.open_new_server(),
        ProviderRow::Provider(name) => {
            if state.takes_no_key(&name) {
                state.toast = Some((
                    format!("{} runs locally", provider_label(&name)),
                    Some("no key needed".to_owned()),
                    false,
                ));
            } else {
                state.open_provider_form(&name);
            }
        }
    }
}

/// Handles one key while the connect form is open.
pub(super) fn handle_connect_key(state: &mut AppState, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let plain = key.modifiers - KeyModifiers::SHIFT == KeyModifiers::NONE;
    let typed = state.login_input.clone();
    match (ctrl, key.code) {
        (true, KeyCode::Char('u')) => clear_field(state),
        (true, KeyCode::Char('w')) => delete_word(state),
        (true, KeyCode::Char('a' | 'e' | 'v'))
        | (false, KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End) => {}
        (true, KeyCode::Char('c')) => cancel_connect(state),
        (true, KeyCode::Char('o')) => open_docs(state),
        (_, KeyCode::Tab) if state.screen == Screen::Onboarding => state.skip_step(),
        (_, KeyCode::Esc) => go_back_field(state),
        (_, KeyCode::Enter) => submit_field(state),
        (_, KeyCode::Backspace) => pop_field(state),
        (false, KeyCode::Char(ch)) if plain => push_field(state, ch),
        _ => {}
    }
    if state.login_input != typed
        && let Some(form) = state.connect.as_mut()
    {
        // What was said was about another key.
        form.key = KeyState::Typed;
        form.error = None;
    }
}

/// Opens the page on which the provider of the form tells how to get a key.
pub(super) fn open_docs(state: &mut AppState) {
    let form = state.connect.as_ref().filter(|_| state.screen == Screen::Onboarding);
    if let Some(page) = form.and_then(|form| state.docs_of(&form.provider_name())) {
        state.push_action(UiAction::OpenPage(page));
    }
}

/// Adds pasted text to the connect form's current field, never to the prompt.
pub(super) fn paste_connect(state: &mut AppState, text: &str) {
    let clean: String = text.chars().filter(|ch| *ch != '\n' && *ch != '\r').collect();
    let Some(field) = state.connect.as_ref().map(|form| form.field) else {
        return;
    };
    match field {
        ConnectField::Key => {
            state.login_input.push_str(&clean);
            if state.screen == Screen::Onboarding {
                state.check_typed_key(false);
            }
        }
        ConnectField::Name => {
            if let Some(form) = state.connect.as_mut() {
                form.name.push_str(&clean);
            }
        }
        ConnectField::Address => {
            if let Some(form) = state.connect.as_mut() {
                form.address.push_str(&clean);
            }
        }
    }
}

fn push_field(state: &mut AppState, ch: char) {
    let Some(field) = state.connect.as_ref().map(|form| form.field) else {
        return;
    };
    match field {
        ConnectField::Key => state.login_input.push(ch),
        ConnectField::Name => {
            if let Some(form) = state.connect.as_mut() {
                form.name.push(ch);
            }
        }
        ConnectField::Address => {
            if let Some(form) = state.connect.as_mut() {
                form.address.push(ch);
            }
        }
    }
}

fn pop_field(state: &mut AppState) {
    let Some(field) = state.connect.as_ref().map(|form| form.field) else {
        return;
    };
    match field {
        ConnectField::Key => {
            state.login_input.pop();
        }
        ConnectField::Name => {
            if let Some(form) = state.connect.as_mut() {
                form.name.pop();
            }
        }
        ConnectField::Address => {
            if let Some(form) = state.connect.as_mut() {
                form.address.pop();
            }
        }
    }
}

fn clear_field(state: &mut AppState) {
    let Some(field) = state.connect.as_ref().map(|form| form.field) else {
        return;
    };
    match field {
        ConnectField::Key => state.login_input.clear(),
        ConnectField::Name => {
            if let Some(form) = state.connect.as_mut() {
                form.name.clear();
            }
        }
        ConnectField::Address => {
            if let Some(form) = state.connect.as_mut() {
                form.address.clear();
            }
        }
    }
}

fn delete_word(state: &mut AppState) {
    let Some(field) = state.connect.as_ref().map(|form| form.field) else {
        return;
    };
    match field {
        ConnectField::Key => delete_last_word(&mut state.login_input),
        ConnectField::Name => {
            if let Some(form) = state.connect.as_mut() {
                delete_last_word(&mut form.name);
            }
        }
        ConnectField::Address => {
            if let Some(form) = state.connect.as_mut() {
                delete_last_word(&mut form.address);
            }
        }
    }
}

fn set_error(state: &mut AppState, reason: String) {
    if let Some(form) = state.connect.as_mut() {
        form.error = Some(reason);
    }
}

pub(crate) fn submit_field(state: &mut AppState) {
    let Some(form) = state.connect.clone() else {
        return;
    };
    match form.field {
        ConnectField::Name => match validate_name(state, &form) {
            Ok(name) => {
                if let Some(form) = state.connect.as_mut() {
                    form.name = name;
                    form.field = ConnectField::Address;
                    form.error = None;
                }
            }
            Err(reason) => set_error(state, reason),
        },
        ConnectField::Address => match validate_address(&form.address) {
            Ok(address) => {
                if let Some(form) = state.connect.as_mut() {
                    form.address = address;
                    form.field = ConnectField::Key;
                    form.error = None;
                }
            }
            Err(reason) => set_error(state, reason),
        },
        ConnectField::Key if state.screen == Screen::Onboarding => submit_key(state, &form),
        ConnectField::Key => finish_key(state),
    }
}

/// Saves the key in setup once the provider takes it, or once the user has read why nobody knows.
fn submit_key(state: &mut AppState, form: &ConnectForm) {
    let name = form.provider_name();
    if state.login_input.trim().is_empty() {
        if form.needs_address || state.provider_is_local(&name) {
            finish_key(state);
        } else {
            set_error(state, "Paste a key first, or skip this step with tab.".to_owned());
        }
        return;
    }
    match &form.key {
        KeyState::Typed | KeyState::Asked { .. } | KeyState::Said(KeyCheck::Refused(_)) => state.check_typed_key(true),
        KeyState::Said(KeyCheck::Works | KeyCheck::Open | KeyCheck::Unknown(_)) => finish_key(state),
    }
}

fn validate_name(state: &AppState, form: &ConnectForm) -> Result<String, String> {
    let name = form.name.trim();
    if name.is_empty() {
        return Err("a name is needed".to_owned());
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err("a name may use letters, digits, - and _ only".to_owned());
    }
    if !name.starts_with(|ch: char| ch.is_ascii_alphanumeric()) {
        return Err("a name starts with a letter or a digit".to_owned());
    }
    // ez has a name of its own for OpenAI's other format, which takes the OpenAI key.
    let exists = name == "openai-responses" || state.providers().iter().any(|(provider, _)| provider == name);
    if exists {
        return Err(format!("{name} already exists"));
    }
    Ok(name.to_owned())
}

fn validate_address(raw: &str) -> Result<String, String> {
    let address = raw.trim();
    check_address(address)
        .map(|()| address.to_owned())
        .map_err(|error| error.to_string())
}

/// Saves what the form has, and goes on.
pub(crate) fn finish_key(state: &mut AppState) {
    let Some(form) = state.connect.clone() else {
        return;
    };
    let provider = form.provider_name();
    let secret = state.login_input.trim().to_owned();
    if form.needs_address {
        let Ok(address) = validate_address(&form.address) else {
            if let Some(form) = state.connect.as_mut() {
                form.field = ConnectField::Address;
                form.error = Some("write an address like https://host/v1".to_owned());
            }
            return;
        };
        state.save_provider_address(&provider, &address);
    }
    if secret.is_empty() {
        if !form.needs_address && state.screen != Screen::Onboarding {
            state.close_login();
        } else {
            state.finish_connect(&provider, ConnectOutcome::AddressOnly);
        }
        return;
    }
    state.push_action(UiAction::SaveKey {
        provider: provider.clone(),
        key: secret,
    });
    state.finish_connect(&provider, ConnectOutcome::KeySaved);
}

pub(crate) fn go_back_field(state: &mut AppState) {
    let Some(form) = state.connect.as_mut().filter(|form| !form.is_at_first_field()) else {
        cancel_connect(state);
        return;
    };
    form.error = None;
    form.key = KeyState::Typed;
    if form.field == ConnectField::Key {
        form.field = ConnectField::Address;
        state.login_input.clear();
    } else {
        form.field = ConnectField::Name;
    }
}

fn cancel_connect(state: &mut AppState) {
    state.close_login();
    state.key_awaited = false;
    if state.pick.connecting && state.screen == Screen::Login {
        state.go_back();
    }
}
