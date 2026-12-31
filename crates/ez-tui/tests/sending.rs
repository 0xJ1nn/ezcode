//! Messages written while a turn runs: queued, steered, pushed, edited.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{Event, MemberState, ModelId, SessionAction, Setting, UiAction, WhileWorking};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, TranscriptItem};

mod frame;
mod shots;

fn working() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    said(&mut state, "m-1", "add billing webhooks");
    status(&mut state, MemberState::Tool);
    state
}

fn said(state: &mut AppState, id: &str, text: &str) {
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: id.to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    });
}

fn status(state: &mut AppState, doing: MemberState) {
    state.apply_event(Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state: doing,
    });
}

fn write(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        handle_key(state, KeyEvent::from(KeyCode::Char(ch)));
    }
}

fn enter(state: &mut AppState, modifiers: KeyModifiers) {
    handle_key(state, KeyEvent::new(KeyCode::Enter, modifiers));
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

fn told(action: SessionAction) -> UiAction {
    UiAction::Session("s-1".to_owned(), action)
}

#[test]
fn enter_queues_and_alt_enter_steers_until_the_choice_is_turned_around() {
    let mut state = working();
    write(&mut state, "one");
    enter(&mut state, KeyModifiers::NONE);
    assert_eq!(state.view.queued, ["one"]);
    assert_eq!(state.pending_actions, [told(SessionAction::Queue("one".to_owned()))]);
    state.pending_actions.clear();
    write(&mut state, "two");
    enter(&mut state, KeyModifiers::ALT);
    assert_eq!(state.pending_actions, [told(SessionAction::Steer("two".to_owned()))]);

    state.pending_actions.clear();
    click(&mut state, "queue:choose:steer");
    assert_eq!(
        state.pending_actions,
        [UiAction::Save(vec![Setting::WhileWorking(WhileWorking::Steer)])]
    );
    state.pending_actions.clear();
    write(&mut state, "three");
    enter(&mut state, KeyModifiers::NONE);
    assert_eq!(state.pending_actions, [told(SessionAction::Steer("three".to_owned()))]);
    write(&mut state, "four");
    enter(&mut state, KeyModifiers::ALT);
    assert_eq!(state.view.queued, ["one", "four"]);
}

#[test]
fn a_queued_message_can_be_pushed_in_either_way() {
    let mut state = working();
    state.view.queued = vec!["one".to_owned(), "two".to_owned(), "three".to_owned()];
    click(&mut state, "queue:steer:1");
    click(&mut state, "queue:now:0");
    assert_eq!(
        state.pending_actions,
        [
            told(SessionAction::Unqueue("two".to_owned())),
            told(SessionAction::Steer("two".to_owned())),
            told(SessionAction::Unqueue("one".to_owned())),
            told(SessionAction::SteerNow("one".to_owned())),
        ]
    );
    assert_eq!(state.view.queued, ["three"]);
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
    assert!(
        state.view.queued.is_empty(),
        "^g with nothing written pushes the first one"
    );
}

#[test]
fn a_queued_message_can_be_edited_and_removed_without_losing_a_draft() {
    let mut state = working();
    state.view.queued = vec!["one".to_owned(), "two".to_owned()];
    click(&mut state, "queue:drop:0");
    write(&mut state, "draft");
    click(&mut state, "queue:edit:0");
    assert_eq!((state.view.input.as_str(), state.view.queued.len()), ("draft", 1));
    state.clear_input();
    click(&mut state, "queue:edit:0");
    assert_eq!((state.view.input.as_str(), state.view.queued.len()), ("two", 0));
}

#[test]
fn a_steered_message_shows_until_it_is_read_and_is_not_a_turn() {
    let mut state = working();
    write(&mut state, "use tabs");
    enter(&mut state, KeyModifiers::ALT);
    assert_eq!(state.view.steering, ["use tabs"]);
    said(&mut state, "m-5", "use tabs");
    assert!(state.view.steering.is_empty());
    assert_eq!(state.view.turns(), 1);
    assert!(matches!(
        state.view.transcript.last(),
        Some(TranscriptItem::User { steer: true, .. })
    ));
}

#[test]
fn the_ways_to_send_show_only_while_a_turn_runs() {
    let mut state = working();
    state.view.queued = vec![
        "also add a test for refunds".to_owned(),
        "then update docs/webhooks.md".to_owned(),
    ];
    state.view.steering = vec!["use the existing retry helper".to_owned()];
    write(&mut state, "add a retry test for bad signatures");
    shots::snapshot_screen("queue_and_steer", &mut state, 120, 40);
    shots::snapshot_screen("queue_and_steer", &mut state, 80, 24);
    status(&mut state, MemberState::Idle);
    let text = frame::rows(&mut state, 120, 40).concat();
    assert!(!text.contains("steer now") || !state.view.queued.is_empty());
    assert!(!text.contains("⏎ queue"));
}

fn opened_with_a_message(screen: Screen, model: &str) -> AppState {
    let model = ModelId {
        provider: "lab".to_owned(),
        id: model.to_owned(),
    };
    let mut state = AppState::new(screen, "~/shop", model);
    state.send_first("fix the cart");
    state
}

fn is_sent(state: &AppState) -> bool {
    let prompt = SessionAction::Prompt("fix the cart".to_owned());
    let mut actions = state.pending_actions.iter();
    actions.any(|action| matches!(action, UiAction::Session(_, said) if *said == prompt))
}

#[test]
fn the_message_the_app_was_opened_with_is_sent_at_once() {
    let state = opened_with_a_message(Screen::Home, "small");
    assert!(is_sent(&state));
    assert_eq!(state.screen, Screen::Session);
    assert!(state.view.input.is_empty());
}

#[test]
fn the_message_the_app_was_opened_with_waits_in_the_prompt_while_there_is_no_setup_or_no_model() {
    for (screen, model) in [(Screen::Onboarding, "small"), (Screen::Home, "")] {
        let state = opened_with_a_message(screen, model);
        assert!(!is_sent(&state), "{screen:?}");
        assert_eq!(state.view.input.to_string(), "fix the cart", "{screen:?}");
    }
}
