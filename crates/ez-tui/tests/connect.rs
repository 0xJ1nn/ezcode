//! Connecting a provider: the list, the form, its refusals, and the model step after it.

use crossterm::event::{KeyCode, KeyEvent};
use ez_core::{Config, Setting};
use ez_models::ModelEntry;
use ez_protocol::ModelId;
use ez_tui::input::handle_key;
use ez_tui::store::connect::ConnectField;
use ez_tui::store::{AppState, Screen, UiAction};

mod frame;
mod shots;

fn fresh(screen: Screen) -> AppState {
    let none = ModelId {
        provider: String::new(),
        id: String::new(),
    };
    let mut state = AppState::new(screen, "~/checkout", none);
    state.view.id = "s-1".to_owned();
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn write(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        press(state, KeyCode::Char(ch));
    }
}

fn text(state: &mut AppState, width: u16, height: u16) -> String {
    frame::rows(state, width, height).join("\n")
}

fn entry(provider: &str, id: &str) -> ModelEntry {
    ModelEntry {
        provider: provider.to_owned(),
        id: id.to_owned(),
        label: id.to_owned(),
        address: None,
        format: None,
        context_window: 1_000,
        input_per_million: Some(0.0),
        output_per_million: Some(0.0),
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: ez_models::Thinks::default(),
    }
}

fn no_key_in_frame(state: &mut AppState, key: &str) {
    for (width, height) in [(120, 40), (80, 24)] {
        let shown = text(state, width, height);
        assert!(!shown.contains(key), "key leaked at {width}x{height}: {shown}");
    }
    assert!(state.view.input.is_empty() && state.input_history.is_empty());
}

#[test]
fn the_login_list_is_alphabetical_searchable_and_says_which_keys_exist() {
    let mut state = fresh(Screen::Login);
    state.doctor_rows = vec![(
        "models".to_owned(),
        "anthropic".to_owned(),
        "pass",
        "configured".to_owned(),
    )];
    let names: Vec<String> = state.providers().into_iter().map(|(name, _)| name).collect();
    assert!(names.windows(2).all(|pair| pair[0] <= pair[1]), "alphabetical");
    let screen = text(&mut state, 120, 40);
    let another = screen.find("another server…").unwrap_or(usize::MAX);
    let listed = screen.find("anthropic").unwrap_or(0);
    assert!(another < listed, "{screen}");
    assert!(screen.contains("key saved"), "{screen}");
    shots::snapshot_screen("connect_list", &mut state, 120, 40);
    shots::snapshot_screen("connect_list", &mut state, 80, 24);

    write(&mut state, "lmst");
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("lm studio"), "{screen}");
    assert!(!screen.contains("anthropic"), "{screen}");
    assert!(screen.contains("no key needed"), "{screen}");
    assert!(screen.contains("Runs on this computer. No key is needed."), "{screen}");
    assert!(screen.contains("http://localhost:1234/v1"), "{screen}");

    state.query.clear();
    write(&mut state, "bedrock");
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("No address known"), "{screen}");
    assert!(screen.contains("system's keychain"), "{screen}");
}

#[test]
fn first_run_asks_at_setup_and_skipping_goes_to_quick_start_for_good() {
    let mut state = fresh(Screen::Intro);
    press(&mut state, KeyCode::Char(' '));
    assert_eq!((state.screen, state.tab), (Screen::Onboarding, 0));
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("› Later"), "{screen}");
    assert!(screen.contains("another server…"), "{screen}");
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::QuickStart);
    assert!(state.onboarded);
    assert_eq!(state.pending_actions, [UiAction::Save(vec![Setting::Onboarded(true)])]);
    press(&mut state, KeyCode::Char('x'));
    assert_eq!(state.screen, Screen::QuickStart);
}

#[test]
fn setup_enter_through_later_changes_nothing() {
    let mut state = fresh(Screen::Home);
    state.open_setup();
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("› Later"), "{screen}");
    for _ in 0..6 {
        press(&mut state, KeyCode::Enter);
    }
    assert_eq!(state.screen, Screen::Home);
    assert!(state.onboarded);
    let provider_changes = state
        .pending_actions
        .iter()
        .any(|action| matches!(action, UiAction::Save(settings) if settings.iter().any(|s| matches!(s, Setting::ProviderBaseUrl { .. }))));
    assert!(!provider_changes);
    assert!(
        !state
            .pending_actions
            .iter()
            .any(|action| matches!(action, UiAction::SaveKey { .. }))
    );
}

#[test]
fn another_server_asks_name_address_and_key_and_saves_both() {
    let mut state = fresh(Screen::Login);
    press(&mut state, KeyCode::Enter);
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
    setting.apply(&mut cfg);
    assert_eq!(
        cfg.providers["lab-1"].base_url.as_deref(),
        Some("https://models.example/v1")
    );
    no_key_in_frame(&mut state, "sk-live-9");
}

#[test]
fn another_server_can_be_left_with_an_empty_key() {
    let mut state = fresh(Screen::Login);
    press(&mut state, KeyCode::Enter);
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
    let mut state = fresh(Screen::Login);
    press(&mut state, KeyCode::Enter);
    write(&mut state, "lab");
    press(&mut state, KeyCode::Esc);
    assert!(state.connect.is_none());
    press(&mut state, KeyCode::Enter);
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "https://models.example/v1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-key");
    assert!(text(&mut state, 120, 40).contains("esc  back"));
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
    let mut state = fresh(Screen::Login);
    press(&mut state, KeyCode::Enter);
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
    let mut state = fresh(Screen::Login);
    press(&mut state, KeyCode::Enter);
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
    let mut state = fresh(Screen::Login);
    press(&mut state, KeyCode::Enter);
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
    let mut state = fresh(Screen::Login);
    write(&mut state, "anthropic");
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_some());
    assert_eq!(state.connect.as_ref().map(|form| form.field), Some(ConnectField::Key));
    write(&mut state, "sk-live-key");
    no_key_in_frame(&mut state, "sk-live-key");
    assert!(text(&mut state, 120, 40).contains(&"•".repeat(11)));
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        state.pending_actions,
        [UiAction::SaveKey {
            provider: "anthropic".to_owned(),
            key: "sk-live-key".to_owned(),
        }]
    );
    no_key_in_frame(&mut state, "sk-live-key");
}

#[test]
fn after_connecting_a_provider_setup_opens_models_searching_for_it() {
    let mut state = fresh(Screen::Home);
    state.open_setup();
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "https://models.example/v1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-live-9");
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.tab), (Screen::Onboarding, 1));
    assert_eq!(state.query, "lab-1/");
    state.catalog.merge(vec![entry("lab-1", "swift-9")]);
    state.selected = 1;
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("lab-1/swift-9"), "{screen}");
    shots::snapshot_screen("connect_model", &mut state, 120, 40);
    shots::snapshot_screen("connect_model", &mut state, 80, 24);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.provider, "lab-1");
    assert_eq!(state.view.model.id, "swift-9");
    assert_eq!(state.tab, 2);
}

#[test]
fn a_missing_key_opens_its_form_and_an_unknown_address_opens_address_first() {
    let mut state = fresh(Screen::Session);
    state.needs_key("s-1".to_owned(), "anthropic", "No API key".to_owned());
    assert_eq!(state.screen, Screen::Login);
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
