//! Several sessions open at once: each keeps its own events, questions, queue and draft.

use crossterm::event::{KeyCode, KeyEvent};
use ez_core::{PermissionMode, Question};
use ez_protocol::{Event, MemberState, ModelId, ToolResult};
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::store::{
    AppState, PendingApproval, SavedSession, Screen, SessionAction, Standing, TranscriptItem, UiAction,
};
use serde_json::{Value, json};

mod frame;
mod shots;

fn model() -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    }
}

/// Session `a` behind, session `b` on screen.
fn two() -> AppState {
    let mut state = AppState::new(Screen::Session, "~/checkout", model());
    state.view.id = "a".to_owned();
    user(&mut state, "a", "upgrade to node 22");
    state.new_session();
    state.view.id = "b".to_owned();
    user(&mut state, "b", "billing webhooks");
    state
}

fn user(state: &mut AppState, session: &str, text: &str) {
    state.apply_event(Event::MessageUser {
        session_id: session.to_owned(),
        message_id: "m-1".to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    });
}

fn status(state: &mut AppState, session: &str, doing: MemberState) {
    state.apply_event(Event::Status {
        session_id: session.to_owned(),
        member: "solo".to_owned(),
        state: doing,
    });
}

fn say(state: &mut AppState, session: &str, text: &str) {
    state.apply_event(Event::MessageDelta {
        session_id: session.to_owned(),
        message_id: "m-2".to_owned(),
        text: text.to_owned(),
    });
}

fn press(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        handle_key(state, KeyEvent::from(KeyCode::Char(ch)));
    }
    handle_key(state, KeyEvent::from(KeyCode::Enter));
}

#[test]
fn what_happens_in_one_session_stays_there() {
    let mut state = two();
    status(&mut state, "a", MemberState::Thinking);
    say(&mut state, "a", "from a");
    say(&mut state, "nobody", "from a closed tab");
    assert!(!state.view.is_busy());
    assert_eq!(state.view.transcript.len(), 1);
    state.show_tab(0);
    assert!(state.view.is_busy());
    assert!(matches!(state.view.transcript.last(), Some(TranscriptItem::Reply { text, .. }) if text == "from a"));
}

#[test]
fn a_draft_waits_in_its_own_tab() {
    let mut state = two();
    state.insert_input("only for b");
    state.show_tab(0);
    assert!(state.view.input.is_empty());
    press(&mut state, "for a");
    assert_eq!(
        state.pending_actions,
        [UiAction::Session(
            "a".to_owned(),
            SessionAction::Prompt("for a".to_owned())
        )]
    );
    state.show_tab(1);
    assert_eq!(state.view.input, "only for b");
}

#[test]
fn a_draft_is_kept_by_the_host_whichever_tab_it_is_in() {
    let mut state = two();
    state.insert_input("for b");
    state.show_tab(0);
    state.insert_input("for a");
    state.keep_drafts();
    state.keep_drafts();
    let draft = |id: &str, text: &str| UiAction::Draft(id.to_owned(), text.to_owned());
    assert_eq!(state.pending_actions, [draft("a", "for a"), draft("b", "for b")]);
}

#[test]
fn two_quick_messages_are_sent_one_after_the_other() {
    let mut state = two();
    press(&mut state, "one");
    press(&mut state, "two");
    let told = |action| UiAction::Session("b".to_owned(), action);
    let sent = [
        told(SessionAction::Prompt("one".to_owned())),
        told(SessionAction::Queue("two".to_owned())),
    ];
    assert_eq!(state.pending_actions, sent);
    assert_eq!(state.view.queued, ["two"]);
}

#[test]
fn tabs_and_the_header_say_who_needs_you() {
    let mut state = two();
    status(&mut state, "a", MemberState::NeedsYou);
    if let Some(view) = state.session_mut("a") {
        view.pending_approval = Some(PendingApproval {
            number: 1,
            question: Question::new("shell", "npm test", &Value::Null, false),
            open: false,
        });
    }
    shots::snapshot_screen("sessions_needs_you", &mut state, 120, 40);
}

#[test]
fn a_turn_that_ends_out_of_sight_is_marked_until_seen() {
    let mut state = two();
    status(&mut state, "a", MemberState::Thinking);
    status(&mut state, "a", MemberState::Idle);
    assert!(state.session_mut("a").is_some_and(|view| view.done_unseen));
    state.show_tab(0);
    assert!(!state.view.done_unseen);
}

#[test]
fn a_session_at_work_is_not_closed_by_a_click() {
    let mut state = two();
    status(&mut state, "b", MemberState::Tool);
    state.close_session();
    assert!(state.pending_actions.is_empty() && state.view.id == "b");
    status(&mut state, "b", MemberState::Idle);
    state.close_session();
    assert_eq!(state.pending_actions, [UiAction::Close("b".to_owned())]);
    assert_eq!(state.view.id, "a");
    state.close_session();
    assert_eq!(state.screen, Screen::Home);
    assert!(state.view.is_empty() && state.view.id != "a");
}

#[test]
fn a_tab_for_a_session_that_could_not_be_opened_is_closed_again() {
    let mut state = two();
    state.open_session("broken");
    assert_eq!(state.view.id, "broken");
    state.close_unopened("broken");
    assert_eq!(state.view.id, "b");
    assert!(state.sessions_open().all(|view| view.id != "broken"));

    state.open_session("also-broken");
    state.show_tab(0);
    state.close_unopened("also-broken");
    assert!(state.sessions_open().all(|view| view.id != "also-broken"));
    assert_eq!(state.sessions_open().count(), 2);
}

#[test]
fn opening_a_session_twice_shows_the_same_tab() {
    let mut state = two();
    state.sessions = vec![SavedSession {
        id: "old".to_owned(),
        title: "an old one".to_owned(),
        folder: "/work".to_owned(),
        model: "fake/scripted".to_owned(),
        turns: 1,
        active_at: 1,
    }];
    state.open_session("old");
    state.show_tab(0);
    state.open_session("old");
    assert_eq!(state.pending_actions, [UiAction::Open("old".to_owned())]);
    assert_eq!((state.sessions_open().count(), state.view.id.as_str()), (3, "old"));
}

#[test]
fn a_session_cut_off_at_work_comes_back_waiting() {
    let mut state = two();
    state.open_session("old");
    let session_id = "old".to_owned();
    let events = vec![
        Event::MessageUser {
            session_id: session_id.clone(),
            message_id: "m-1".to_owned(),
            text: "run the tests".to_owned(),
            images: Vec::new(),
        },
        Event::Status {
            session_id: session_id.clone(),
            member: "solo".to_owned(),
            state: MemberState::Tool,
        },
        Event::ToolCall {
            session_id: session_id.clone(),
            call_id: "c-1".to_owned(),
            name: "shell".to_owned(),
            input: json!({ "command": "npm test" }),
        },
        Event::ToolCall {
            session_id: session_id.clone(),
            call_id: "c-2".to_owned(),
            name: "read".to_owned(),
            input: json!({ "path": "a" }),
        },
        Event::ToolResultEvent {
            session_id,
            call_id: "c-2".to_owned(),
            result: ToolResult::Ok { output: json!("a") },
        },
    ];
    state.replay("old", events, Standing::default());
    assert_eq!(state.view.title, "run the tests");
    assert!(!state.view.is_busy() && !state.view.turn_active);
    let cut =
        |item: &TranscriptItem| matches!(item, TranscriptItem::Tool { name, failed: true, .. } if name == "shell");
    assert!(state.view.transcript.iter().any(cut));
    press(&mut state, "r");
    let again = UiAction::Session("old".to_owned(), SessionAction::Retry);
    assert_eq!(state.pending_actions.last(), Some(&again), "it can be tried again");
}

#[test]
fn a_running_session_comes_back_as_it_stands() {
    let mut state = two();
    let started = Event::MessageUser {
        session_id: "b".to_owned(),
        message_id: "m-1".to_owned(),
        text: "run the tests".to_owned(),
        images: Vec::new(),
    };
    let working = Event::Status {
        session_id: "b".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Tool,
    };
    let standing = Standing {
        turn_ms: Some(90_000),
        ask: None,
        queue: vec!["then push".to_owned()],
        mode: PermissionMode::Bypass,
        draft: "and af".to_owned(),
    };
    state.tick_ms = 500;
    state.replay("b", vec![started, working], standing);
    let view = &state.view;
    assert!(view.is_busy() && view.turn_active);
    assert_eq!((view.turn_ms(1_500), view.turns()), (91_000, 1));
    assert_eq!(
        (view.queued.as_slice(), view.mode),
        (["then push".to_owned()].as_slice(), PermissionMode::Bypass)
    );
    assert_eq!((view.input.as_str(), view.input_cursor), ("and af", 6));
    state.keep_drafts();
    assert!(state.pending_actions.is_empty(), "the host knows this draft already");
}

#[test]
fn a_session_is_filled_once_however_often_it_is_opened() {
    let mut state = two();
    state.view.queued = vec!["next".to_owned()];
    state.insert_input("mine");
    let said = Event::MessageUser {
        session_id: "b".to_owned(),
        message_id: "m-1".to_owned(),
        text: "billing webhooks".to_owned(),
        images: Vec::new(),
    };
    let standing = Standing {
        draft: "older".to_owned(),
        ..Standing::default()
    };
    state.replay("b", vec![said], standing);
    assert_eq!((state.view.turns(), state.view.input.as_str()), (1, "mine"));
    assert_eq!(state.view.queued, ["next"]);
    let back = UiAction::Session("b".to_owned(), SessionAction::Queue("next".to_owned()));
    assert_eq!(state.pending_actions, [back], "a queue the host lost goes back to it");
}

#[test]
fn sessions_left_behind_open_on_home_and_nowhere_else() {
    let mut state = two();
    state.open_left(&["left".to_owned()]);
    assert!(state.pending_actions.is_empty());
    let mut state = AppState::new(Screen::Home, "~/checkout", model());
    state.open_left(&["left".to_owned()]);
    assert_eq!(state.pending_actions, [UiAction::Open("left".to_owned())]);
    assert_eq!((state.screen, state.view.id.as_str()), (Screen::Session, "left"));
}

#[test]
fn rewinding_waits_for_the_turn() {
    let mut state = two();
    status(&mut state, "b", MemberState::Thinking);
    state.run_command(CommandId::Rewind);
    assert_eq!(state.screen, Screen::Session);
    assert!(state.pending_actions.is_empty());
}
