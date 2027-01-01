//! The to-do list, the files a session changed, and the diff viewer.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{
    ChangedFile, Event, FileDiff, FileKind, MemberState, ModelId, SessionAction, TokenUsage, ToolResult, UiAction,
};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, TranscriptItem};
use serde_json::json;

mod frame;
mod shots;

const DIFF: &str = "@@ -86,5 +86,7 @@ class Invoice {\n   }\n \n-export async function markPaid(inv) {\n+export async function markPaid(inv, tx = db) {\n   const row = await tx.invoices.find(inv.id)\n+  if (row.paid) return row\n+  // paid once, even when the webhook is replayed\n   return tx.invoices.update(inv.id, { paid: true })\n@@ -120,2 +122,3 @@\n a\n+b\n c";

fn changed(path: &str, kind: FileKind, added: u64, removed: u64) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        kind,
        added,
        removed,
    }
}

fn files() -> Vec<ChangedFile> {
    vec![
        changed("billing/invoices.ts", FileKind::Modified, 4, 1),
        changed("billing/webhooks.ts", FileKind::Modified, 18, 4),
        changed("tests/replay.test.ts", FileKind::Added, 40, 0),
    ]
}

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "add billing webhooks".to_owned(),
        images: Vec::new(),
    });
    state
}

fn call(state: &mut AppState, id: &str, name: &str, input: serde_json::Value, result: ToolResult) {
    state.apply_event(Event::ToolCall {
        session_id: "s-1".to_owned(),
        call_id: id.to_owned(),
        name: name.to_owned(),
        input,
    });
    state.apply_event(Event::ToolResultEvent {
        session_id: "s-1".to_owned(),
        call_id: id.to_owned(),
        result,
    });
}

fn ok(text: &str) -> ToolResult {
    ToolResult::Ok { output: json!(text) }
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

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn viewing() -> AppState {
    let mut state = session();
    let entry = |file: ChangedFile| FileDiff {
        file,
        diff: DIFF.to_owned(),
        changed_outside: false,
    };
    state.view.changes.update(files().into_iter().map(entry).collect());
    state.screen = Screen::Diff;
    state
}

#[test]
fn the_bar_follows_the_todo_tool_and_the_changed_files() {
    let mut state = session();
    let steps = json!({ "items": [
        { "text": "verify the signature", "status": "done" },
        { "text": "mark invoices paid", "status": "in_progress" },
        { "text": "replay tests", "status": "pending" },
    ] });
    call(&mut state, "c-1", "todo", steps, ok("1 of 3 done"));
    call(&mut state, "c-2", "todo", json!({ "items": "nonsense" }), ok(""));
    assert_eq!(state.view.todo.len(), 3, "a list that cannot be read changes nothing");
    state.apply_event(Event::FilesChanged {
        session_id: "s-1".to_owned(),
        files: files(),
    });
    state.view.member_state = MemberState::Tool;
    shots::snapshot_screen("todo_files", &mut state, 120, 40);
    state.view.member_state = MemberState::Idle;
    click(&mut state, "files:diff");
    assert_eq!(state.screen, Screen::Diff);
    let list = UiAction::Session("s-1".to_owned(), SessionAction::ListChanges);
    assert_eq!(state.pending_actions, [list]);
}

#[test]
fn the_viewer_shows_one_or_two_columns() {
    let mut state = viewing();
    shots::snapshot_screen("diff", &mut state, 120, 40);
    press(&mut state, KeyCode::Char('s'));
    shots::snapshot_screen("diff_split", &mut state, 120, 40);
    state.split_diff = false;
    shots::snapshot_screen("diff", &mut state, 80, 24);
}

#[test]
fn keys_move_mark_and_send_back() {
    let mut state = viewing();
    let _ = frame::rows(&mut state, 120, 14);
    press(&mut state, KeyCode::Char('j'));
    assert!(state.view.changes.top > 0);
    press(&mut state, KeyCode::Char('k'));
    assert_eq!((state.view.changes.open, state.view.changes.top), (0, 0));
    press(&mut state, KeyCode::Char('a'));
    press(&mut state, KeyCode::Tab);
    assert_eq!((state.view.changes.open, state.view.changes.approved.len()), (1, 1));
    press(&mut state, KeyCode::Char('b'));
    assert_eq!(state.screen, Screen::Session);
    assert_eq!(state.view.input, "In `billing/webhooks.ts`: ");
}

#[test]
fn a_failed_edit_does_not_look_like_a_good_one() {
    let mut state = session();
    let failed = ToolResult::Error {
        message: "edit 1: old was not found in the file".to_owned(),
    };
    call(&mut state, "c-1", "edit", json!({ "path": "a.rs" }), failed);
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(screen.contains("old was not found"), "{screen}");
    assert!(!screen.contains("full diff"), "{screen}");
}

#[test]
fn a_long_output_opens_and_closes() {
    let mut state = session();
    let output: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    call(&mut state, "c-1", "shell", json!({ "command": "ls" }), ok(&output));
    let collapsed = frame::rows(&mut state, 120, 40).join("\n");
    assert!(
        collapsed.contains("1 tool call") && !collapsed.contains("line 30"),
        "{collapsed}"
    );
    click(&mut state, "group:c-1");
    let grouped = frame::rows(&mut state, 120, 40).join("\n");
    assert!(
        grouped.contains("30 lines") && !grouped.contains("line 30"),
        "{grouped}"
    );
    click(&mut state, "tool:1");
    assert!(frame::rows(&mut state, 120, 60).join("\n").contains("line 30"));
    click(&mut state, "tool:1");
    assert!(!frame::rows(&mut state, 120, 60).join("\n").contains("line 30"));
}

#[test]
fn reading_further_up_is_not_disturbed_by_new_lines() {
    let mut state = session();
    for n in 1..=40 {
        state.view.transcript.push(TranscriptItem::note(format!("note {n}.")));
    }
    let _ = frame::rows(&mut state, 120, 30);
    state.view.scroll = 20;
    let before = frame::rows(&mut state, 120, 30);
    state.view.transcript.push(TranscriptItem::note("something new"));
    let after = frame::rows(&mut state, 120, 30);
    // The scrollbar in the last cells moves, since there is more to scroll through.
    let text = |rows: &[String]| -> Vec<String> { rows.iter().map(|row| row.chars().take(118).collect()).collect() };
    assert_eq!(text(&before[4..18]), text(&after[4..18]));
    click(&mut state, "key:latest");
    assert!(frame::rows(&mut state, 120, 30).join("\n").contains("something new"));
}

#[test]
fn the_last_turn_can_be_copied_retried_and_forked() {
    let mut state = session();
    state.styles.tokens = ez_protocol::TokensStyle::Line;
    for text in ["First.", " Second."] {
        state.apply_event(Event::MessageDelta {
            session_id: "s-1".to_owned(),
            message_id: "m-2".to_owned(),
            text: text.to_owned(),
        });
    }
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-2".to_owned(),
        usage: TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
        truncated: false,
        model: None,
    });
    state.apply_event(Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Idle,
    });
    for word in ["copy", "fork", "retry"] {
        click(&mut state, &format!("turn:{word}"));
    }
    assert_eq!(
        state.pending_actions,
        [
            UiAction::Copy("First. Second.".to_owned()),
            UiAction::ForkSession("s-1".to_owned()),
            UiAction::Session(
                "s-1".to_owned(),
                SessionAction::Prompt("add billing webhooks".to_owned())
            ),
        ]
    );
}
