//! The connect form: name, address and key, one field after the other.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_models::check_address;

use crate::store::connect::{ConnectField, ConnectForm, ConnectOutcome, ProviderList, ProviderRow, provider_label};
use crate::store::input_buf::delete_last_word;
use crate::store::{AppState, Screen, UiAction};

/// Opens the form of the row picked on the login screen.
pub(super) fn open_login_selected(state: &mut AppState) {
    let rows = state.provider_rows(ProviderList::Login);
    if rows.is_empty() {
        return;
    }
    state.selected = state.selected.min(rows.len() - 1);
    match rows[state.selected].clone() {
        ProviderRow::Later => {}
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

/// Takes what is picked in the Provider step of setup.
pub(super) fn advance_provider(state: &mut AppState) {
    if state.connect.is_some() {
        submit_field(state);
        return;
    }
    let rows = state.provider_rows(ProviderList::Setup);
    if rows.is_empty() {
        return;
    }
    state.selected = state.selected.min(rows.len() - 1);
    match rows[state.selected].clone() {
        ProviderRow::Later => crate::input::actions::open_setup_step(state, 1),
        ProviderRow::NewServer => state.open_new_server(),
        ProviderRow::Provider(name) => {
            if state.provider_is_local(&name) {
                state.open_setup_model(&name);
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
    match (ctrl, key.code) {
        (true, KeyCode::Char('u')) => clear_field(state),
        (true, KeyCode::Char('w')) => delete_word(state),
        (true, KeyCode::Char('a' | 'e' | 'v'))
        | (false, KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End) => {}
        (true, KeyCode::Char('c')) => cancel_connect(state),
        (_, KeyCode::Esc) => go_back_field(state),
        (_, KeyCode::Enter) => submit_field(state),
        (_, KeyCode::Backspace) => pop_field(state),
        (false, KeyCode::Char(ch)) if plain => push_field(state, ch),
        _ => {}
    }
}

/// Adds pasted text to the connect form's current field, never to the prompt.
pub(super) fn paste_connect(state: &mut AppState, text: &str) {
    let clean: String = text.chars().filter(|ch| *ch != '\n' && *ch != '\r').collect();
    let Some(field) = state.connect.as_ref().map(|form| form.field) else {
        return;
    };
    match field {
        ConnectField::Key => state.login_input.push_str(&clean),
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

fn submit_field(state: &mut AppState) {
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
        ConnectField::Key => finish_key(state, &form),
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

fn finish_key(state: &mut AppState, form: &ConnectForm) {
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

pub(super) fn go_back_field(state: &mut AppState) {
    let Some(form) = state.connect.as_mut().filter(|form| !form.is_at_first_field()) else {
        cancel_connect(state);
        return;
    };
    form.error = None;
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
