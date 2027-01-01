//! The connect form: name, address and key, one field after the other.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_models::check_address;
use ez_protocol::{KeyCheck, UiAction};

use crate::store::AppState;
use crate::store::connect::{ConnectField, ConnectForm, ConnectOutcome, KeyState};
use crate::store::input_buf::delete_last_word;

/// Handles one key while the connect form is open.
pub(super) fn handle_connect_key(state: &mut AppState, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let plain = key.modifiers - KeyModifiers::SHIFT == KeyModifiers::NONE;
    let typed = state.login_input.clone();
    let before_name = state.connect.as_ref().map(|f| f.name.clone());
    let before_addr = state.connect.as_ref().map(|f| f.address.clone());
    match (ctrl, key.code) {
        (true, KeyCode::Char('u')) => clear_field(state),
        (true, KeyCode::Char('w')) => delete_word(state),
        (true, KeyCode::Char('a' | 'e' | 'v'))
        | (false, KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End) => {}
        (true, KeyCode::Char('c')) => cancel_connect(state),
        (true, KeyCode::Char('l')) if state.connect.as_ref().is_some_and(|f| f.provider_name() == "openai") => {
            state.start_oauth("openai");
            return;
        }
        (true, KeyCode::Char('o')) => open_docs(state),
        (_, KeyCode::Esc) => go_back_field(state),
        (_, KeyCode::Enter) => submit_field(state),
        (_, KeyCode::Backspace) => pop_field(state),
        (false, KeyCode::Char(ch)) if plain => push_field(state, ch),
        _ => {}
    }
    if let Some(form) = state.connect.as_mut() {
        let key_changed = state.login_input != typed;
        let field_changed =
            key_changed || before_name.as_deref() != Some(&form.name) || before_addr.as_deref() != Some(&form.address);
        if key_changed {
            // What was said was about another key.
            form.key = KeyState::Typed;
        }
        if field_changed {
            form.error = None;
        }
    }
}

/// Opens the page on which the provider of the form tells how to get a key.
pub(super) fn open_docs(state: &mut AppState) {
    if let Some(page) = state
        .connect
        .as_ref()
        .and_then(|form| state.docs_of(&form.provider_name()))
    {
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
            if let Some(form) = state.connect.as_mut() {
                form.error = None;
            }
            state.login_input.push_str(&clean);
            state.check_typed_key(false);
        }
        ConnectField::Name => {
            if let Some(form) = state.connect.as_mut() {
                form.name.push_str(&clean);
                form.error = None;
            }
        }
        ConnectField::Address => {
            if let Some(form) = state.connect.as_mut() {
                form.address.push_str(&clean);
                form.error = None;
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
        ConnectField::Key => submit_key(state, &form),
    }
}

/// Saves the key once the provider takes it, or once the user has read why nobody knows.
fn submit_key(state: &mut AppState, form: &ConnectForm) {
    let name = form.provider_name();
    if state.login_input.trim().is_empty() {
        if form.needs_address || state.provider_is_local(&name) {
            finish_key(state);
        } else {
            set_error(state, "Paste a key first.".to_owned());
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
        state.finish_connect(&provider, ConnectOutcome::AddressOnly);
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
}
