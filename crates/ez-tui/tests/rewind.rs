//! The rewind dialog says what goes back, and the transcript follows.

use crossterm::event::{KeyCode, KeyEvent};
use ez_protocol::{Event, ModelId};
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, FileEffect, RewindPoint, Screen, SessionAction, TodoStatus, TranscriptItem, UiAction};
use serde_json::json;

mod frame;
mod shots;

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    for (id, text) in [
        ("m-1", "add billing webhooks"),
        ("m-4", "add a replay test"),
        ("m-9", "run it"),
    ] {
        state.apply_event(Event::MessageUser {
            session_id: "s-1".to_owned(),
            message_id: id.to_owned(),
            text: text.to_owned(),
            images: Vec::new(),
        });
    }
    state
}

fn point(turn: u64, label: &str, files: &[(&str, FileEffect)]) -> RewindPoint {
    RewindPoint {
        turn,
        label: label.to_owned(),
        files: files
            .iter()
            .map(|(path, effect)| ((*path).to_owned(), *effect))
            .collect(),
    }
}

#[test]
fn the_dialog_shows_what_each_turn_takes_back() {
    let mut state = session();
    state.run_command(CommandId::Rewind);
    assert_eq!(
        state.pending_actions,
        [UiAction::Session("s-1".to_owned(), SessionAction::ListRewind)]
    );
    let undone = FileEffect::Undone { added: 18, removed: 4 };
    state.view.rewind_points = vec![
        point(0, "", &[("billing/webhooks.ts", undone)]),
        point(
            1,
            "add billing webhooks",
            &[
                ("billing/webhooks.ts", undone),
                ("billing/invoices.ts", FileEffect::Kept),
                ("tests/replay.test.ts", FileEffect::Removed),
            ],
        ),
        point(2, "add a replay test", &[]),
        point(3, "run it", &[]),
    ];
    state.selected = 2;
    shots::snapshot_screen("rewind", &mut state, 120, 40);
    shots::snapshot_screen("rewind", &mut state, 80, 24);
}

#[test]
fn going_back_takes_the_transcript_with_it() {
    let mut state = session();
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 1,
        message_id: "m-4".to_owned(),
        restored: vec!["a.rs".to_owned()],
        kept: vec!["b.rs".to_owned()],
    });
    assert_eq!(state.view.turns(), 1);
    assert!(matches!(
        state.view.transcript.last(),
        Some(TranscriptItem::Notice { text, .. })
            if text == "rewound to turn 1 · 1 file restored · kept b.rs, changed outside ez"
    ));
}

#[test]
fn the_todo_list_goes_back_with_the_turns() {
    let mut state = session();
    let mut plan = |message_id: &str, call_id: &str, status: &str| {
        state.apply_event(Event::MessageUser {
            session_id: "s-1".to_owned(),
            message_id: message_id.to_owned(),
            text: "go on".to_owned(),
            images: Vec::new(),
        });
        state.apply_event(Event::ToolCall {
            session_id: "s-1".to_owned(),
            call_id: call_id.to_owned(),
            name: "todo".to_owned(),
            input: json!({"items": [{"text": "add a test", "status": status}]}),
        });
    };
    plan("m-10", "c-1", "pending");
    plan("m-11", "c-2", "done");
    let mut go_back = |turn: u64, message_id: &str| {
        state.apply_event(Event::SessionRewound {
            session_id: "s-1".to_owned(),
            turn,
            message_id: message_id.to_owned(),
            restored: Vec::new(),
            kept: Vec::new(),
        });
        state.view.todo.iter().map(|step| step.status).collect::<Vec<_>>()
    };
    assert_eq!(go_back(4, "m-11"), [TodoStatus::Pending]);
    assert_eq!(go_back(3, "m-10"), []);
}

#[test]
fn enter_goes_back_but_never_to_where_the_session_is() {
    let mut state = session();
    state.screen = Screen::Rewind;
    state.view.rewind_points = vec![point(0, "", &[]), point(1, "one", &[]), point(2, "two", &[])];
    state.selected = 0;
    handle_key(&mut state, KeyEvent::from(KeyCode::Enter));
    assert!(state.pending_actions.is_empty() && state.screen == Screen::Rewind);
    state.selected = 1;
    handle_key(&mut state, KeyEvent::from(KeyCode::Enter));
    assert_eq!(
        state.pending_actions,
        [UiAction::Session("s-1".to_owned(), SessionAction::RewindTo(1))]
    );
    assert_eq!(state.screen, Screen::Session);
}

#[test]
fn the_edges_of_the_session_never_stand_against_the_dialog() {
    let mut state = session();
    state.view.rewind_points = vec![point(0, "", &[]), point(1, "add billing webhooks", &[])];
    state.screen = Screen::Rewind;
    for width in [46, 80, 112, 120] {
        let rows = frame::rows(&mut state, width, 32);
        let dialog = rows
            .iter()
            .filter(|row| row.contains("─ rewind ─") || row.contains("turns  "));
        for row in dialog {
            assert!(row.starts_with(" ") && row.ends_with(' '), "at {width} columns: {row}");
        }
    }
}
