//! The first run chooses nothing for the user and loses nothing they wrote.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{ErrorCause, Event, ModelEntry, ModelId, SavedSession, SessionAction, Setting, UiAction};
use ez_tui::commands::filter_commands;
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, SetupRow};
use providers::{open_form, takes_the_key};

mod frame;
mod providers;
mod shots;

fn fresh() -> AppState {
    let none = ModelId {
        provider: String::new(),
        id: String::new(),
    };
    let mut state = AppState::new(Screen::Home, "~/checkout", none);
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
        thinks: ez_protocol::Thinks::default(),
        released: None,
    }
}

#[test]
fn the_first_message_asks_for_a_model_and_waits_for_it() {
    let mut state = fresh();
    write(&mut state, "add billing webhooks");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor]);
    assert_eq!(
        (state.screen, state.view.input.as_str()),
        (Screen::Models, "add billing webhooks")
    );

    state.own_model = Some(entry("swift-9"));
    state.catalog.merge(vec![entry("swift-9")]);
    let key = ("models".to_owned(), "acme".to_owned(), "pass", "configured".to_owned());
    state.checked(vec![key]);
    write(&mut state, "acme swi");
    press(&mut state, KeyCode::Enter);
    let picked = entry("swift-9").model_id();
    assert_eq!(
        state.pending_actions[1],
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
        cause: ErrorCause::Other,
    });
    assert!(frame::rows(&mut state, 100, 30).join("\n").contains("THE END"));
}

#[test]
fn a_typed_setup_opens_it() {
    let mut state = fresh();
    write(&mut state, "/setup");
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.setup_row), (Screen::Onboarding, SetupRow::Look));
}

#[test]
fn a_provider_from_the_config_can_get_its_key_here() {
    let mut state = fresh();
    state.own_model = Some(entry("swift-9"));
    state.provider_configs.insert(
        "acme".to_owned(),
        ez_protocol::ProviderConfig {
            base_url: Some("https://acme.test/v1".to_owned()),
            ..Default::default()
        },
    );
    open_form(&mut state, "acme");
    write(&mut state, "k1");
    press(&mut state, KeyCode::Enter);
    takes_the_key(&mut state);
    let save = UiAction::SaveKey {
        provider: "acme".to_owned(),
        key: "k1".to_owned(),
    };
    assert_eq!(state.pending_actions.last(), Some(&save));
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

    state.open_models();
    click(&mut state, "models:use");
    assert!(state.connect.is_some());
    state.close_login();
    state.screen = Screen::Settings;
    let before = state.look;
    click(&mut state, "setting:0");
    assert_ne!(state.look, before);
}

#[test]
fn every_command_in_the_list_can_be_reached_seen_and_clicked() {
    let mut state = fresh();
    state.screen = Screen::Help;
    state.selected = 0;
    shots::snapshot_screen("commands", &mut state, 120, 40);
    let count = filter_commands("").len();
    for index in 0..count {
        state.selected = index;
        let rows = frame::rows(&mut state, 100, 24).join("\n");
        assert!(rows.contains(filter_commands("")[index].label), "{index}");
    }
    press(&mut state, KeyCode::End);
    let _ = frame::rows(&mut state, 100, 24);
    let last = state.selected;
    press(&mut state, KeyCode::Down);
    let _ = frame::rows(&mut state, 100, 24);
    assert!(last >= count - 1);
    assert_eq!(state.selected, last, "the end of the list is the end");
    write(&mut state, "usage");
    click(&mut state, "command:0");
    assert_eq!(state.screen, Screen::Usage);
}

#[test]
fn the_window_in_the_config_counts_for_a_local_model() {
    let mut state = fresh();
    let local = |window| ModelEntry {
        provider: "ollama".to_owned(),
        context_window: window,
        ..entry("qwen3")
    };
    state.catalog.merge(vec![local(40_960)]);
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
