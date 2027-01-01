//! Tool steps drawn from the events the engine really sends.

use crossterm::event::{KeyCode, KeyEvent};
use ez_core::question;
use ez_protocol::{ErrorCause, Event, ModelId, PendingApproval, SessionAction, ToolResult, TranscriptMode, UiAction};
use ez_tui::input::handle_key;
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen};
use ez_tui::theme::{Hue, Palette};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn run_tool(state: &mut AppState, id: &str, name: &str, input: &str, output: &str) {
    let session_id = "s-1".to_owned();
    state.apply_event(Event::ToolCall {
        session_id: session_id.clone(),
        call_id: id.to_owned(),
        name: name.to_owned(),
        input: serde_json::from_str(input).unwrap_or_default(),
    });
    state.tick_ms += 1500;
    state.apply_event(Event::ToolResultEvent {
        session_id,
        call_id: id.to_owned(),
        result: ToolResult::Ok { output: output.into() },
    });
}

fn model() -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    }
}

fn draw(state: &mut AppState) -> (Buffer, Vec<String>) {
    let area = Rect::new(0, 0, 120, 40);
    let mut buf = Buffer::empty(area);
    render(&mut buf, area, state);
    let rows = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf.cell((x, y)).map_or(" ", |cell| cell.symbol()))
                .collect()
        })
        .collect();
    (buf, rows)
}

#[test]
fn steps_read_like_sentences_not_like_json() {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "fake".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/demo", model);
    state.view.id = "s-1".to_owned();
    state.transcript = TranscriptMode::Detailed;
    run_tool(&mut state, "1", "read", r#"{"path":"math.js"}"#, "1\tfn\n2\tend");
    run_tool(
        &mut state,
        "2",
        "edit",
        r#"{"edits":[{"old":"a - b","new":"a + b"}],"path":"math.js"}"#,
        "@@ -7,2 +7,2 @@\n keep\n-  return a - b\n+  return a + b",
    );
    run_tool(&mut state, "3", "shell", r#"{"command":"node math.js"}"#, "5");
    let (buf, rows) = draw(&mut state);
    let row = |needle: &str| rows.iter().position(|line| line.contains(needle));

    assert!(rows.iter().all(|line| !line.contains('{')), "{}", rows.join("\n"));
    assert!(row("read  math.js").is_some());
    assert!(row("2 lines").is_some(), "a read says how much it read");
    assert!(row("run  node math.js").is_some());
    let edit = row("edit  math.js  +1 −1").unwrap_or_default();
    assert!(rows[edit].contains("1.5s"), "{}", rows[edit]);
    let removed = row("8  −   return a - b").unwrap_or_default();
    let x = rows[removed].chars().position(|c| c == '8').unwrap_or_default() as u16;
    let pal = Palette::for_look(state.look);
    // The surface of a changed line starts two cells before its number.
    let tint = buf.cell((x - 2, removed as u16)).and_then(|cell| cell.style().bg);
    assert_eq!(tint, Some(pal.glow(Hue::Del, 0.26)));
}

#[test]
fn the_wait_for_an_answer_is_not_counted_as_work() {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "fake".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/demo", model);
    state.view.id = "s-1".to_owned();
    state.transcript = TranscriptMode::Detailed;
    state.apply_event(Event::ToolCall {
        session_id: "s-1".to_owned(),
        call_id: "1".to_owned(),
        name: "shell".to_owned(),
        input: serde_json::json!({"command": "ls"}),
    });
    state.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: question("shell", "ls", &serde_json::Value::Null, false),
        open: false,
    });
    state.tick_ms += 30_000;
    let (_, asking) = draw(&mut state);
    assert!(asking.iter().any(|line| line.contains("waiting for your answer")));
    assert!(asking.iter().all(|line| !line.contains("30s")));

    let now = state.tick_ms;
    state.view.close_approval(now);
    state.tick_ms += 2_000;
    let (_, running) = draw(&mut state);
    let step = running.iter().find(|line| line.contains("run  ls")).cloned();
    assert!(step.unwrap_or_default().contains("2.0s"));
}

#[test]
fn r_and_enter_tries_a_failed_turn_again_but_a_sentence_never_does() {
    let mut state = AppState::new(Screen::Session, "/work", model());
    state.view.id = "s".to_owned();
    state.apply_event(Event::SessionError {
        session_id: "s".to_owned(),
        message: "busy".to_owned(),
        retryable: true,
        retry_after_ms: None,
        cause: ErrorCause::Other,
    });
    for ch in "run it".chars() {
        handle_key(&mut state, KeyEvent::from(KeyCode::Char(ch)));
    }
    assert_eq!(state.view.input, "run it");
    assert!(state.pending_actions.is_empty());
    state.clear_input();
    handle_key(&mut state, KeyEvent::from(KeyCode::Char('r')));
    assert!(state.pending_actions.is_empty());
    handle_key(&mut state, KeyEvent::from(KeyCode::Enter));
    assert_eq!(
        state.pending_actions,
        [UiAction::Session("s".to_owned(), SessionAction::Retry)]
    );
}
