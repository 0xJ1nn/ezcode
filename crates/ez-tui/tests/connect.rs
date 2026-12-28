//! Connecting a provider: the list, the form, and its refusals.

use crossterm::event::KeyCode;
use ez_core::Config;
use ez_protocol::{Setting, UiAction};
use ez_tui::store::connect::ConnectField;
use ez_tui::store::{AppState, Screen};
use providers::{fresh, open_form, press, takes_the_key, write};

mod frame;
mod providers;
mod shots;

/// The form for another server, open at its name.
fn new_server() -> AppState {
    let mut state = fresh(Screen::Session);
    open_form(&mut state, "another server");
    state.pending_actions.clear();
    state
}

fn text(state: &mut AppState, width: u16, height: u16) -> String {
    frame::rows(state, width, height).join("\n")
}

fn no_key_in_frame(state: &mut AppState, key: &str) {
    for (width, height) in [(120, 40), (80, 24)] {
        let shown = text(state, width, height);
        assert!(!shown.contains(key), "key leaked at {width}x{height}: {shown}");
    }
    assert!(state.view.input.is_empty() && state.input_history.is_empty());
}

#[test]
fn every_provider_is_in_the_list_and_found_by_typing() {
    let mut state = fresh(Screen::Session);
    state.open_models();
    state.checked(vec![providers::ready("anthropic", "configured")]);
    let screen = text(&mut state, 120, 60);
    assert!(
        screen.contains("1 connected") && screen.contains("✓ Anthropic"),
        "{screen}"
    );
    let offered = screen.matches("○ ").count() + screen.matches("✓ ").count();
    // One row each, one more for another server, and one for the key of the connected provider. Google has two names
    // and one row.
    assert!(state.providers().iter().any(|(name, _)| name == "gemini"));
    assert_eq!(offered, state.providers().len() + 1, "{screen}");

    write(&mut state, "lm st");
    let screen = text(&mut state, 120, 40);
    assert!(
        screen.contains("LM Studio") && screen.contains("not running"),
        "{screen}"
    );
    assert!(!screen.contains("Anthropic"), "{screen}");
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_none(), "a runner on this computer takes no key");
    let said = state.toast.as_ref().map(|toast| toast.0.as_str());
    assert_eq!(said, Some("LM Studio is not running"));
}

#[test]
fn another_server_asks_name_address_and_key_and_saves_both() {
    let mut state = new_server();
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Name));
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        state.connect.as_ref().map(|form| form.field),
        Some(ConnectField::Address)
    );
    write(&mut state, "https://models.example/v1");
    shots::snapshot_screen("connect_form", &mut state, 120, 40);
    shots::snapshot_screen("connect_form", &mut state, 80, 24);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Key));
    write(&mut state, "sk-live-9");
    assert!(text(&mut state, 120, 40).contains(&"•".repeat(9)));
    shots::snapshot_screen("connect_key", &mut state, 120, 40);
    shots::snapshot_screen("connect_key", &mut state, 80, 24);
    no_key_in_frame(&mut state, "sk-live-9");
    press(&mut state, KeyCode::Enter);
    takes_the_key(&mut state);
    state
        .pending_actions
        .retain(|action| !matches!(action, UiAction::CheckKey { .. }));
    let base_url = "https://models.example/v1".to_owned();
    let expected = [
        UiAction::Save(vec![Setting::ProviderBaseUrl {
            provider: "lab-1".to_owned(),
            base_url: base_url.clone(),
        }]),
        UiAction::SaveKey {
            provider: "lab-1".to_owned(),
            key: "sk-live-9".to_owned(),
        },
    ];
    assert_eq!(state.pending_actions, expected);
    let mut cfg = Config::default();
    let setting = Setting::ProviderBaseUrl {
        provider: "lab-1".to_owned(),
        base_url,
    };
    cfg.apply(setting);
    assert_eq!(
        cfg.providers["lab-1"].base_url.as_deref(),
        Some("https://models.example/v1")
    );
    no_key_in_frame(&mut state, "sk-live-9");
}

#[test]
fn another_server_can_be_left_with_an_empty_key() {
    let mut state = new_server();
    write(&mut state, "local-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "http://127.0.0.1:8080/v1");
    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        state.pending_actions,
        [UiAction::Save(vec![Setting::ProviderBaseUrl {
            provider: "local-1".to_owned(),
            base_url: "http://127.0.0.1:8080/v1".to_owned(),
        }])]
    );
}

#[test]
fn escape_goes_back_one_field_and_out_of_the_first() {
    let mut state = new_server();
    write(&mut state, "lab");
    press(&mut state, KeyCode::Esc);
    assert!(state.connect.is_none() && state.screen == Screen::Models);
    press(&mut state, KeyCode::Enter);
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "https://models.example/v1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-key");
    assert!(text(&mut state, 120, 40).contains("esc back"));
    press(&mut state, KeyCode::Esc);
    assert_eq!(
        state.connect.as_ref().map(|form| form.field),
        Some(ConnectField::Address)
    );
    assert!(state.login_input.is_empty());
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Name));
}

#[test]
fn a_bad_name_is_refused_with_a_reason() {
    let mut state = new_server();
    write(&mut state, "bad name");
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("letters, digits, - and _ only"), "{screen}");
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Name));

    for _ in 0..3 {
        press(&mut state, KeyCode::Char('a'));
    }
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 80, 24);
    assert!(screen.contains("letters, digits, - and _ only"), "{screen}");

    if let Some(form) = state.connect.as_mut() {
        form.name.clear();
    }
    write(&mut state, "anthropic");
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("anthropic already exists"), "{screen}");

    if let Some(form) = state.connect.as_mut() {
        form.name.clear();
    }
    write(&mut state, "openai-responses");
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("openai-responses already exists"), "{screen}");

    if let Some(form) = state.connect.as_mut() {
        form.name.clear();
    }
    write(&mut state, "--lab");
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("starts with a letter or a digit"), "{screen}");
}

#[test]
fn a_bad_address_is_refused_with_a_reason() {
    let mut state = new_server();
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "ftp://models.example/v1");
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("write an address like https://host/v1"), "{screen}");
    assert_eq!(
        state.connect.as_ref().map(|form| form.field),
        Some(ConnectField::Address)
    );
}

#[test]
fn plain_http_to_a_public_host_is_refused() {
    let mut state = new_server();
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "http://models.example/v1");
    press(&mut state, KeyCode::Enter);
    let screen = text(&mut state, 120, 40);
    assert!(
        screen.contains("plain http is only for this computer or a private network"),
        "{screen}"
    );
    assert_eq!(
        state.connect.as_ref().map(|form| form.field),
        Some(ConnectField::Address)
    );
    assert!(state.pending_actions.is_empty());

    if let Some(form) = state.connect.as_mut() {
        form.address.clear();
    }
    write(&mut state, "http://192.168.1.5:8080/v1");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Key));
}

#[test]
fn a_listed_provider_with_a_key_keeps_the_key_out_of_every_frame() {
    let mut state = fresh(Screen::Session);
    open_form(&mut state, "anthropic");
    state.pending_actions.clear();
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Key));
    write(&mut state, "sk-live-key");
    no_key_in_frame(&mut state, "sk-live-key");
    assert!(text(&mut state, 120, 40).contains(&"•".repeat(11)));
    press(&mut state, KeyCode::Enter);
    no_key_in_frame(&mut state, "sk-live-key");
    takes_the_key(&mut state);
    assert_eq!(
        state.pending_actions.last(),
        Some(&UiAction::SaveKey {
            provider: "anthropic".to_owned(),
            key: "sk-live-key".to_owned(),
        })
    );
    no_key_in_frame(&mut state, "sk-live-key");
}

#[test]
fn a_missing_key_opens_its_form_and_an_unknown_address_opens_address_first() {
    let mut state = fresh(Screen::Session);
    state.needs_key("s-1".to_owned(), "anthropic", "No API key".to_owned());
    assert_eq!(state.screen, Screen::Models);
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Key));
    assert!(state.connect.is_some() && state.key_awaited);

    let mut state = fresh(Screen::Session);
    state.provider_configs.insert("mylab".to_owned(), Default::default());
    state.needs_key("s-1".to_owned(), "mylab", "No API key".to_owned());
    assert_eq!(
        state.connect.as_ref().map(|form| form.field),
        Some(ConnectField::Address)
    );
    assert!(state.key_awaited);
    write(&mut state, "https://mylab.example/v1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-key");
    press(&mut state, KeyCode::Enter);
    takes_the_key(&mut state);
    assert_eq!(state.screen, Screen::Session);
    assert!(state.pending_actions.iter().any(|action| matches!(
        action,
        UiAction::Save(settings) if settings.iter().any(|setting| matches!(
            setting,
            Setting::ProviderBaseUrl { provider, base_url }
                if provider == "mylab" && base_url == "https://mylab.example/v1"
        ))
    )));
    assert!(state.pending_actions.iter().any(|action| matches!(
        action,
        UiAction::SaveKey { provider, key } if provider == "mylab" && key == "sk-key"
    )));
}

#[test]
fn a_longer_list_of_providers_leaves_the_picked_one_picked() {
    let mut state = fresh(Screen::Session);
    state.open_models();
    while !text(&mut state, 120, 60).contains("› ○ Mistral") {
        let before = state.selected;
        press(&mut state, KeyCode::Down);
        let _ = text(&mut state, 120, 60);
        assert_ne!(state.selected, before, "Mistral is in the list");
    }
    let mut longer = state.catalog.clone();
    longer.merge(vec![providers::entry("acme", "m")]);
    state.take_models(longer);
    press(&mut state, KeyCode::Enter);
    let opened = state.connect.as_ref().and_then(|form| form.provider.clone());
    assert_eq!(opened.as_deref(), Some("mistral"));
}
