//! The first run chooses nothing for the user and loses nothing they wrote.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::{Look, Motion, PermissionMode, Setting};
use ez_models::ModelEntry;
use ez_protocol::{Event, ModelId};
use ez_tui::commands::filter_commands;
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, SavedSession, Screen, SessionAction, UiAction};

mod frame;
mod shots;

fn fresh() -> AppState {
    let none = ModelId {
        provider: String::new(),
        id: String::new(),
    };
    let mut state = AppState::new(Screen::QuickStart, "~/checkout", none);
    state.view.id = "s-1".to_owned();
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn write(state: &mut AppState, text: &str) {
    text.chars().for_each(|ch| press(state, KeyCode::Char(ch)));
}

fn click(state: &mut AppState, target: &str) {
    let _ = frame::rows(state, 120, 40);
    let spot = state
        .hits
        .iter()
        .rev()
        .find(|hit| hit.target == target)
        .map(|hit| hit.rect);
    assert!(spot.is_some(), "{target} can be clicked");
    if let Some(spot) = spot {
        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: spot.x,
            row: spot.y,
            modifiers: KeyModifiers::NONE,
        };
        handle_mouse(state, event);
    }
}

fn entry(id: &str) -> ModelEntry {
    ModelEntry {
        provider: "acme".to_owned(),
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
fn the_first_message_asks_for_a_model_and_waits_for_it() {
    let mut state = fresh();
    shots::snapshot_screen("quick_start", &mut state, 120, 40);
    write(&mut state, "add billing webhooks");
    press(&mut state, KeyCode::Enter);
    let onboarded = UiAction::Save(vec![Setting::Onboarded(true)]);
    assert_eq!(state.pending_actions, [onboarded, UiAction::RerunDoctor]);
    assert_eq!(
        (state.screen, state.view.input.as_str()),
        (Screen::Models, "add billing webhooks")
    );

    state.own_model = Some(entry("swift-9"));
    state.catalog.merge(vec![entry("swift-9")]);
    write(&mut state, "acme swi");
    shots::snapshot_screen("models_search", &mut state, 120, 40);
    press(&mut state, KeyCode::Enter);
    let picked = entry("swift-9").model_id();
    assert_eq!(
        state.pending_actions[2],
        UiAction::Save(vec![Setting::Model(picked.clone())])
    );
    press(&mut state, KeyCode::Enter);
    let sent = SessionAction::Prompt("add billing webhooks".to_owned());
    assert_eq!(
        state.pending_actions.last(),
        Some(&UiAction::Session("s-1".to_owned(), sent))
    );
}

#[test]
fn every_model_in_a_long_list_can_be_reached_and_clicked() {
    let mut state = fresh();
    state.own_model = Some(entry("m000"));
    for n in 0..200 {
        let id = format!("m{n:03}");
        state.catalog.merge(vec![entry(&id)]);
    }
    state.screen = Screen::Models;
    write(&mut state, "acme");
    for _ in 0..500 {
        press(&mut state, KeyCode::Down);
    }
    let end = frame::rows(&mut state, 120, 40).join("\n");
    assert!(end.contains("200 found") && end.contains("m199"), "{end}");
    click(&mut state, "models:row:196");
    assert_eq!(state.selected, 196);
    click(&mut state, "models:row:196");
    assert_eq!(state.view.model.id, "m196");
}

#[test]
fn the_model_list_is_alphabetical_and_keys_do_not_reorder_it() {
    let mut state = fresh();
    let from = |provider: &str| ModelEntry {
        provider: provider.to_owned(),
        ..entry("swift-9")
    };
    state
        .catalog
        .merge(["acme", "bedrock", "mistral", "openai"].map(from).to_vec());
    state.query = "swift".to_owned();
    let listed = |state: &AppState| {
        let found = state.models_found();
        found.iter().map(|entry| entry.provider.clone()).collect::<Vec<_>>()
    };
    assert_eq!(listed(&state), ["acme", "bedrock", "mistral", "openai"]);
    let key = ("models".to_owned(), "mistral".to_owned(), "pass", String::new());
    (state.screen, state.tab, state.selected) = (Screen::Models, 0, 2);
    state.checked(vec![key]);
    assert_eq!(listed(&state), ["acme", "bedrock", "mistral", "openai"]);
    assert_eq!(state.selected, 2, "the picked model stays picked");
}

#[test]
fn a_message_that_could_not_be_sent_comes_back() {
    let mut state = fresh();
    state.screen = Screen::Session;
    state.give_back("s-1", "add billing webhooks".to_owned());
    assert_eq!(state.view.input, "add billing webhooks");
    state.give_back("s-1", "second".to_owned());
    assert_eq!(state.view.queued, ["second"], "what is being written stays");
}

#[test]
fn a_long_error_is_shown_to_its_end() {
    let mut state = fresh();
    state.screen = Screen::Session;
    state.apply_event(Event::SessionError {
        session_id: "s-1".to_owned(),
        message: format!("{}THE END", "a long reason ".repeat(20)),
        retryable: false,
        retry_after_ms: None,
    });
    assert!(frame::rows(&mut state, 100, 30).join("\n").contains("THE END"));
}

#[test]
fn the_quick_starts_buttons_do_what_they_say() {
    let mut state = fresh();
    click(&mut state, "key:setup");
    assert_eq!(state.screen, Screen::Onboarding);
    press(&mut state, KeyCode::Enter);
    let step = frame::rows(&mut state, 120, 40).join("\n");
    assert!(step.contains("› Pick later"), "{step}");

    let mut state = fresh();
    write(&mut state, "/setup");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Onboarding);
}

#[test]
fn a_provider_from_the_config_can_get_its_key_here() {
    let mut state = fresh();
    state.own_model = Some(entry("swift-9"));
    state.provider_configs.insert(
        "acme".to_owned(),
        ez_core::ProviderConfig {
            base_url: Some("https://acme.test/v1".to_owned()),
            ..Default::default()
        },
    );
    state.screen = Screen::Login;
    let row = state.providers().iter().position(|(name, _)| name == "acme");
    assert!(row.is_some());
    click(&mut state, &format!("login:row:{}", row.unwrap_or_default() + 1));
    press(&mut state, KeyCode::Enter);
    write(&mut state, "k1");
    press(&mut state, KeyCode::Enter);
    let save = UiAction::SaveKey {
        provider: "acme".to_owned(),
        key: "k1".to_owned(),
    };
    assert_eq!(state.pending_actions, [save]);
}

fn saved_session(id: &str, title: &str) -> SavedSession {
    SavedSession {
        id: id.to_owned(),
        title: title.to_owned(),
        folder: "/work/checkout".to_owned(),
        model: "fake/scripted".to_owned(),
        turns: 3,
        active_at: 0,
    }
}

#[test]
fn buttons_do_what_their_keys_do_and_a_session_is_deleted_only_when_asked_twice() {
    let mut state = fresh();
    state.view.id = "s-9".to_owned();
    state.sessions = vec![saved_session("s-1", "billing webhooks"), saved_session("s-2", "docs")];
    state.screen = Screen::Sessions;
    shots::snapshot_screen("sessions_page", &mut state, 120, 40);
    let deletes = |state: &AppState| {
        let gone = UiAction::DeleteSession("s-1".to_owned());
        state.pending_actions.contains(&gone)
    };
    click(&mut state, "key:delete");
    assert!(!deletes(&state) && state.toast.is_some());
    state.tick_ms += 60_000;
    click(&mut state, "key:delete");
    assert!(!deletes(&state), "asked too long ago to count");
    click(&mut state, "key:delete");
    assert!(deletes(&state));
    click(&mut state, "key:resume");
    assert_eq!(state.view.id, "s-1");

    state.screen = Screen::Login;
    state.selected = 1;
    click(&mut state, "key:addkey");
    assert!(state.connect.is_some());
    state.close_login();
    state.screen = Screen::Settings;
    let before = state.look;
    click(&mut state, "setting:0");
    assert_ne!(state.look, before);
}

#[test]
fn setup_changes_nothing_when_enter_goes_through_it_and_escape_goes_back() {
    let mut state = fresh();
    state.look = Look::Paper;
    state.default_mode = PermissionMode::Build;
    state.motion = Motion::Calm;
    state.open_setup();
    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Enter);
    shots::snapshot_screen("setup_look", &mut state, 120, 40);
    shots::snapshot_screen("setup_look", &mut state, 80, 24);
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        (state.tab, state.selected),
        (3, 1),
        "Build is picked in the fourth step"
    );
    shots::snapshot_screen("setup_permissions", &mut state, 120, 40);
    press(&mut state, KeyCode::Esc);
    assert_eq!((state.screen, state.tab), (Screen::Onboarding, 2));
    for _ in 0..4 {
        press(&mut state, KeyCode::Enter);
    }
    assert_eq!(
        (state.screen, state.look, state.motion),
        (Screen::QuickStart, Look::Paper, Motion::Calm)
    );
    assert_eq!(state.default_mode, PermissionMode::Build);

    state.open_screen(Screen::Home);
    state.open_setup();
    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Enter);
    click(&mut state, "setup:2");
    click(&mut state, "key:next");
    assert_eq!((state.look, state.tab), (Look::Mono, 3));
    for _ in 0..4 {
        press(&mut state, KeyCode::Esc);
    }
    assert_eq!(state.screen, Screen::Home);
}

#[test]
fn every_command_in_the_list_can_be_reached_seen_and_clicked() {
    let mut state = fresh();
    state.screen = Screen::Palette;
    state.selected = 0;
    shots::snapshot_screen("commands", &mut state, 120, 40);
    let count = filter_commands("").len();
    for index in 0..count {
        state.selected = index;
        let rows = frame::rows(&mut state, 100, 24).join("\n");
        assert!(rows.contains(filter_commands("")[index].label), "{index}");
    }
    press(&mut state, KeyCode::Down);
    let _ = frame::rows(&mut state, 100, 24);
    assert_eq!(state.selected, count - 1, "the end of the list is the end");
    write(&mut state, "usage");
    click(&mut state, "command:0");
    assert_eq!(state.screen, Screen::Usage);
}

#[test]
fn setup_lists_models_with_search_and_pick_later_first() {
    let mut state = fresh();
    click(&mut state, "key:setup");
    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Up);
    let step = frame::rows(&mut state, 120, 40).join("\n");
    assert!(step.contains("› Pick later"), "{step}");
    assert!(step.contains("0 found"), "{step}");
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.tab, state.view.model.id.as_str()), (2, ""), "Pick later goes on");
    let step = frame::rows(&mut state, 120, 40).join("\n");
    assert!(!step.contains("no local models"), "{step}");
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.tab, 1);

    let installed = ModelEntry {
        provider: "lmstudio".to_owned(),
        local: true,
        ..entry("qwen3")
    };
    state.catalog.set_local(vec![installed.clone()], None);
    write(&mut state, "lmstudio/qwen3");
    let step = frame::rows(&mut state, 120, 40).join("\n");
    assert!(step.contains("lmstudio/qwen3"), "{step}");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, installed.model_id());
}

#[test]
fn lm_studio_needs_no_key() {
    let mut state = fresh();
    state.screen = Screen::Login;
    let row = state.providers().iter().position(|(name, _)| name == "lmstudio");
    assert!(row.is_some());
    click(&mut state, &format!("login:row:{}", row.unwrap_or_default() + 1));
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(screen.contains("lm studio"), "{screen}");
    assert!(screen.contains("Runs on this computer. No key is needed."), "{screen}");
    assert!(screen.contains("http://localhost:1234/v1"), "{screen}");
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_none());
}

#[test]
fn the_window_in_the_config_counts_for_a_local_model() {
    let mut state = fresh();
    let local = |window| ModelEntry {
        provider: "ollama".to_owned(),
        context_window: window,
        ..entry("qwen3")
    };
    state.catalog.set_local(vec![local(40_960)], None);
    state.own_model = Some(local(0));
    state.keep_own_model();
    let window = |state: &AppState| {
        state
            .catalog
            .get(&local(0).model_id())
            .map(|entry| entry.context_window)
    };
    assert_eq!(window(&state), Some(40_960));
    state.own_model = Some(local(8_192));
    state.keep_own_model();
    assert_eq!(window(&state), Some(8_192));

    let lab = |window| ModelEntry {
        provider: "lab".to_owned(),
        ..local(window)
    };
    state.catalog.merge(vec![lab(0)]);
    state.own_model = Some(lab(32_768));
    state.keep_own_model();
    let known = state.catalog.get(&lab(0).model_id()).map(|entry| entry.context_window);
    assert_eq!(known, Some(32_768), "the server did not tell its window");
}
