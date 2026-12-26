//! Providers that are already known: their models in setup, their address, and a key that waits.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::ProviderConfig;
use ez_models::{Catalog, ModelEntry};
use ez_protocol::ModelId;
use ez_tui::input::handle_key;
use ez_tui::store::connect::ConnectField;
use ez_tui::store::{AppState, Screen};

mod frame;

fn fresh(screen: Screen) -> AppState {
    let none = ModelId {
        provider: String::new(),
        id: String::new(),
    };
    let mut state = AppState::new(screen, "~/checkout", none);
    state.view.id = "s-1".to_owned();
    state
}

fn at(address: &str) -> ProviderConfig {
    ProviderConfig {
        base_url: Some(address.to_owned()),
        ..ProviderConfig::default()
    }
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

#[test]
fn a_new_list_of_models_leaves_the_picked_one_picked() {
    let mut state = fresh(Screen::Home);
    state.open_setup();
    state.tab = 1;
    state.query = "lab/".to_owned();
    state.selected = 1;
    // Drawn before the server has answered.
    text(&mut state, 120, 40);
    let mut catalog = Catalog::default();
    catalog.merge(vec![entry("lab", "m-1"), entry("lab", "m-2")]);
    state.take_catalog(catalog.clone());
    press(&mut state, KeyCode::Down);
    catalog.merge(vec![entry("lab", "a-0")]);
    state.take_catalog(catalog.clone());
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.id, "m-2");

    state.tab = 1;
    state.query = "lab/my-own".to_owned();
    state.selected = 1;
    state.take_catalog(catalog);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.id, "my-own");
}

#[test]
fn a_known_provider_can_wait_for_its_key_in_setup() {
    let mut state = fresh(Screen::Home);
    let mut catalog = Catalog::default();
    catalog.merge(vec![entry("lab", "m-1")]);
    state.catalog = catalog;
    state
        .provider_configs
        .insert("lab".to_owned(), at("https://models.example/v1"));
    state.open_setup();
    write(&mut state, "lab");
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_some());
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.tab, state.query.as_str()), (1, "lab/"));
}

#[test]
fn a_local_server_with_an_address_elsewhere_takes_a_key_and_hides_the_login_in_it() {
    let mut state = fresh(Screen::Session);
    state
        .provider_configs
        .insert("ollama".to_owned(), at("https://me:hunter2@remote.example/v1"));
    assert!(!state.provider_is_local("ollama") && state.provider_is_local("lmstudio"));
    state.open_screen(Screen::Login);
    write(&mut state, "ollama");
    let screen = text(&mut state, 120, 40);
    assert!(
        screen.contains("https://remote.example/v1") && !screen.contains("hunter2"),
        "{screen}"
    );
}

#[test]
fn a_server_nearby_can_be_given_a_key_and_ctrl_c_closes_its_form() {
    let mut state = fresh(Screen::Session);
    state
        .provider_configs
        .insert("mylab".to_owned(), at("http://127.0.0.1:9000/v1"));
    state.open_screen(Screen::Login);
    write(&mut state, "lmstudio");
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_none());
    state.query.clear();
    write(&mut state, "mylab");
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_some());
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(state.connect.is_none());
}

#[test]
fn a_server_that_only_answers_has_no_key_saved() {
    let mut state = fresh(Screen::Login);
    let row = |detail: &str| vec![("models".to_owned(), "lab".to_owned(), "pass", detail.to_owned())];
    state.doctor_rows = row("answering");
    assert_eq!(state.has_key("lab"), Some(false));
    state.doctor_rows = row("configured");
    assert_eq!(state.has_key("lab"), Some(true));
}

#[test]
fn a_session_whose_provider_has_no_address_is_asked_for_it() {
    let mut state = fresh(Screen::Session);
    state.needs_key("s-1".to_owned(), "mylab", "ez does not know where mylab is".to_owned());
    assert_eq!(state.screen, Screen::Login);
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("address"), "{screen}");
    let asks = state.connect.as_ref().map(|form| form.field);
    assert_eq!(asks, Some(ConnectField::Address));
}

#[test]
fn an_address_alone_takes_the_user_back_to_the_session_that_waits() {
    let mut state = fresh(Screen::Session);
    state.needs_key("s-1".to_owned(), "mylab", "ez does not know where mylab is".to_owned());
    write(&mut state, "http://localhost:9000/v1");
    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Session);
    assert!(state.connect.is_none());
}
