//! The keys and signs people know from other command lines.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ez_protocol::{Event, MemberState, ModelId};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, SessionAction, TranscriptItem, UiAction};

mod frame;
mod shots;

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state.view.transcript.push(TranscriptItem::note("ready"));
    state
}

fn status(state: &mut AppState, doing: MemberState) {
    state.apply_event(Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state: doing,
    });
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn write(state: &mut AppState, text: &str) {
    text.chars().for_each(|ch| press(state, KeyCode::Char(ch)));
}

fn interrupt(state: &mut AppState) {
    handle_key(state, KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
}

fn told(action: SessionAction) -> UiAction {
    UiAction::Session("s-1".to_owned(), action)
}

#[test]
fn interrupt_clears_then_stops_then_quits() {
    let mut state = session();
    status(&mut state, MemberState::Thinking);
    write(&mut state, "half a thought");
    interrupt(&mut state);
    assert!(state.view.input.is_empty() && state.pending_actions.is_empty());
    interrupt(&mut state);
    assert_eq!(state.pending_actions, [told(SessionAction::Cancel)]);
    status(&mut state, MemberState::Idle);
    interrupt(&mut state);
    assert!(!state.should_quit);
    state.tick_ms += 5_000;
    interrupt(&mut state);
    assert!(!state.should_quit, "a press long after the first starts over");
    state.tick_ms += 500;
    interrupt(&mut state);
    assert!(state.should_quit);
}

#[test]
fn escape_twice_opens_rewind_but_stopping_does_not_count() {
    let mut state = session();
    status(&mut state, MemberState::Thinking);
    press(&mut state, KeyCode::Esc);
    status(&mut state, MemberState::Idle);
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Session);
    state.tick_ms += 9_000;
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Session);
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Rewind);
}

#[test]
fn at_names_a_file_and_keeps_the_rest_of_the_message() {
    let mut state = session();
    write(&mut state, "look at @");
    assert_eq!(state.pending_actions, [told(SessionAction::ListFiles)]);
    state.view.project_files = ["src/cart.rs", "src/lib.rs", "tests/cart_test.rs"]
        .map(str::to_owned)
        .to_vec();
    write(&mut state, "cart");
    shots::snapshot_screen("at_files", &mut state, 120, 40);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Tab);
    write(&mut state, "please");
    assert_eq!(state.view.input, "look at @tests/cart_test.rs please");
    press(&mut state, KeyCode::Enter);
    let message = "look at @tests/cart_test.rs please".to_owned();
    assert_eq!(state.pending_actions[1], told(SessionAction::Prompt(message)));
}

#[test]
fn an_address_with_an_at_is_just_text() {
    let mut state = session();
    state.view.project_files = vec!["example.com".to_owned()];
    write(&mut state, "me@example");
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        state.pending_actions,
        [told(SessionAction::Prompt("me@example".to_owned()))]
    );
}

#[test]
fn a_bang_runs_a_command_and_waits_for_a_running_turn() {
    let mut state = session();
    write(&mut state, "!npm test");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "! git status");
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
    assert_eq!(
        state.view.queued,
        ["! git status"],
        "a command is never steered into a turn"
    );
    assert_eq!(
        state.pending_actions,
        [
            told(SessionAction::Run("npm test".to_owned())),
            told(SessionAction::Queue("! git status".to_owned())),
        ]
    );
    assert_eq!(
        SessionAction::from_message("! git status".to_owned()),
        SessionAction::Run("git status".to_owned())
    );
}

#[test]
fn the_wheel_only_scrolls_where_something_scrolls() {
    let mut state = session();
    let wheel = |state: &mut AppState, kind| {
        handle_mouse(
            state,
            MouseEvent {
                kind,
                column: 5,
                row: 5,
                modifiers: KeyModifiers::NONE,
            },
        );
    };
    for screen in [
        Screen::Home,
        Screen::Settings,
        Screen::Login,
        Screen::Models,
        Screen::Keys,
    ] {
        state.screen = screen;
        wheel(&mut state, MouseEventKind::ScrollUp);
        assert_eq!(state.view.scroll, 0, "{screen:?} has no transcript");
    }
    state.screen = Screen::Session;
    state.view.transcript.clear();
    wheel(&mut state, MouseEventKind::ScrollUp);
    assert_eq!(state.view.scroll, 0, "an empty session shows Home");
    state.view.transcript.push(TranscriptItem::note("ready"));
    wheel(&mut state, MouseEventKind::ScrollUp);
    assert_eq!(state.view.scroll, 3);
    wheel(&mut state, MouseEventKind::ScrollDown);
    assert_eq!(state.view.scroll, 0);
}
