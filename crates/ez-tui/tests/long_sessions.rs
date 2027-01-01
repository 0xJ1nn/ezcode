//! Drawn items are remembered between frames, and never shown when they are out of date.

use ez_protocol::{Event, Look, MemberState, ModelId, ToolResult, ToolsStyle, TranscriptMode};
use ez_tui::store::{AppState, Screen};
use serde_json::json;

mod frame;

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state
}

fn say(state: &mut AppState, text: &str) {
    state.apply_event(Event::MessageDelta {
        session_id: "s-1".to_owned(),
        message_id: "m-2".to_owned(),
        text: text.to_owned(),
    });
}

fn ask(state: &mut AppState, id: &str, text: &str) {
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: id.to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    });
}

/// What is on screen now, checked against a session that has never drawn anything.
fn screen(state: &mut AppState) -> String {
    let shown = frame::rows(state, 120, 40);
    state.view.drawn.clear();
    assert_eq!(shown, frame::rows(state, 120, 40), "a remembered item is out of date");
    let _ = frame::rows(state, 120, 40);
    shown.concat()
}

#[test]
fn a_reply_grows_as_it_arrives() {
    let mut state = session();
    ask(&mut state, "m-1", "go");
    say(&mut state, "first");
    assert!(screen(&mut state).contains("first"));
    say(&mut state, " and second");
    assert!(screen(&mut state).contains("first and second"));
}

#[test]
fn a_step_changes_when_it_ends_and_with_its_style() {
    let mut state = session();
    state.transcript = TranscriptMode::Detailed;
    ask(&mut state, "m-1", "go");
    state.apply_event(Event::ToolCall {
        session_id: "s-1".to_owned(),
        call_id: "c-1".to_owned(),
        name: "shell".to_owned(),
        input: json!({ "command": "npm test" }),
    });
    assert!(!screen(&mut state).contains("12 passed"));
    state.apply_event(Event::ToolResultEvent {
        session_id: "s-1".to_owned(),
        call_id: "c-1".to_owned(),
        result: ToolResult::Ok {
            output: json!("12 passed"),
        },
    });
    let tree = screen(&mut state);
    assert!(tree.contains("12 passed"));
    state.styles.tools = ToolsStyle::Framed;
    assert_ne!(screen(&mut state), tree);
    state.look = Look::Paper;
    let _ = screen(&mut state);
}

#[test]
fn going_back_and_writing_again_shows_the_new_text() {
    let mut state = session();
    ask(&mut state, "m-1", "one");
    ask(&mut state, "m-3", "two");
    assert!(screen(&mut state).contains("two"));
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 1,
        message_id: "m-3".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    ask(&mut state, "m-4", "six");
    let text = screen(&mut state);
    assert!(text.contains("six") && !text.contains("two"));
}

#[test]
fn a_session_that_waits_does_not_move() {
    let mut state = session();
    ask(&mut state, "m-1", "go");
    let mut status = |doing| {
        state.apply_event(Event::Status {
            session_id: "s-1".to_owned(),
            member: "solo".to_owned(),
            state: doing,
        });
        state.is_working() || state.shows_object()
    };
    assert!(status(MemberState::Thinking));
    assert!(!status(MemberState::Idle));
}
