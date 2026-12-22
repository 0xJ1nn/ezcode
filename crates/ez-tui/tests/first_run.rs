//! The first run chooses nothing for the user and loses nothing they wrote.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::Setting;
use ez_models::ModelEntry;
use ez_protocol::{Event, ModelId};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, SessionAction, UiAction};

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
        context_window: 1_000,
        input_per_million: Some(0.0),
        output_per_million: Some(0.0),
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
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
    assert_eq!(state.pending_actions, [UiAction::Save(vec![Setting::Onboarded(true)])]);
    assert_eq!(
        (state.screen, state.view.input.as_str()),
        (Screen::Models, "add billing webhooks")
    );

    state
        .catalog
        .entries
        .insert("acme/swift-9".to_owned(), entry("swift-9"));
    press(&mut state, KeyCode::Tab);
    write(&mut state, "acme swi");
    shots::snapshot_screen("models_search", &mut state, 120, 40);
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
fn every_model_in_a_long_list_can_be_reached_and_clicked() {
    let mut state = fresh();
    for n in 0..200 {
        let id = format!("m{n:03}");
        state.catalog.entries.insert(format!("acme/{id}"), entry(&id));
    }
    state.screen = Screen::Models;
    state.tab = 1;
    write(&mut state, "acme");
    for _ in 0..500 {
        press(&mut state, KeyCode::Down);
    }
    let end = frame::rows(&mut state, 120, 40).join("\n");
    assert!(end.contains("200 found") && end.contains("m199"), "{end}");
    click(&mut state, "models:row:190");
    assert_eq!(state.selected, 190);
    click(&mut state, "models:row:190");
    assert_eq!(state.view.model.id, "m190");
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
    assert!(step.contains("◉ Pick later"), "{step}");

    let mut state = fresh();
    write(&mut state, "/setup");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Onboarding);
}

#[test]
fn a_provider_from_the_config_can_get_its_key_here() {
    let mut state = fresh();
    state.own_model = Some(entry("swift-9"));
    state.screen = Screen::Login;
    let last = state.providers().len() - 1;
    click(&mut state, &format!("login:row:{last}"));
    press(&mut state, KeyCode::Enter);
    write(&mut state, "k1");
    press(&mut state, KeyCode::Enter);
    let save = UiAction::SaveKey {
        provider: "acme".to_owned(),
        key: "k1".to_owned(),
    };
    assert_eq!(state.pending_actions, [save]);
}
