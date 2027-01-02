//! Clean active transcript: collapsed tool-call groups, thinking display modes, and ^o verbose toggle.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{Event, ModelId, Setting, ThinkingStyle, ToolResult, TranscriptMode, UiAction};
use ez_tui::commands::CommandId;
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, TranscriptItem};
use serde_json::json;

mod frame;

fn session() -> AppState {
    let mut state = AppState::new(
        Screen::Session,
        "~/checkout",
        ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
    );
    state.view.id = "s-1".to_owned();
    state
}

fn call(state: &mut AppState, id: &str, name: &str, input: serde_json::Value, output: &str, failed: bool) {
    state.apply_event(Event::ToolCall {
        session_id: "s-1".to_owned(),
        call_id: id.to_owned(),
        name: name.to_owned(),
        input,
    });
    state.tick_ms += 400;
    let result = if failed {
        ToolResult::Error {
            message: output.to_owned(),
        }
    } else {
        ToolResult::Ok { output: output.into() }
    };
    state.apply_event(Event::ToolResultEvent {
        session_id: "s-1".to_owned(),
        call_id: id.to_owned(),
        result,
    });
}

fn click(state: &mut AppState, target: &str) {
    let _ = frame::rows(state, 120, 40);
    let spot = state.hits.iter().find(|hit| hit.target == target).map(|hit| hit.rect);
    assert!(spot.is_some(), "missing hit target {target}");
    if let Some(spot) = spot {
        handle_mouse(
            state,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: spot.x + 1,
                row: spot.y,
                modifiers: KeyModifiers::NONE,
            },
        );
    }
}

#[test]
fn consecutive_tool_calls_collapse_with_count_and_expand_on_click_or_ctrl_o() {
    let mut state = session();
    state.view.transcript.push(TranscriptItem::User {
        id: "m-1".to_owned(),
        at: "14:00".to_owned(),
        text: "Fix auth".to_owned(),
        steer: false,
    });
    call(&mut state, "c-1", "read", json!({"path": "a.rs"}), "1\tfn a()", false);
    call(&mut state, "c-2", "read", json!({"path": "b.rs"}), "1\tfn b()", false);
    call(
        &mut state,
        "c-3",
        "search",
        json!({"pattern": "token"}),
        "a.rs:1\nb.rs:2\nc.rs:3",
        false,
    );
    call(
        &mut state,
        "c-4",
        "edit",
        json!({"path": "a.rs"}),
        "@@ -1,1 +1,2 @@\n-old\n+new\n+more",
        false,
    );

    // Compact default: all 4 calls fold into a single summary line showing the count.
    let collapsed = frame::rows(&mut state, 120, 40).join("\n");
    assert!(collapsed.contains("4 tool calls"), "{collapsed}");
    assert!(collapsed.contains("2 read · 1 search · 1 edit"), "{collapsed}");
    assert!(collapsed.contains("+2") && collapsed.contains("−1"), "{collapsed}");
    assert!(!collapsed.contains("c.rs:3"), "raw output stays hidden when collapsed");

    // Clicking the summary row expands just that group.
    click(&mut state, "group:c-1");
    let group_open = frame::rows(&mut state, 120, 40).join("\n");
    assert!(group_open.contains("▾ 4 tool calls"), "{group_open}");
    assert!(group_open.contains("read  a.rs"), "{group_open}");
    assert!(group_open.contains("search  token"), "{group_open}");
    assert!(
        !group_open.contains("c.rs:3"),
        "non-edit outputs stay concise until opened"
    );

    // Clicking again folds it back.
    click(&mut state, "group:c-1");
    let refolded = frame::rows(&mut state, 120, 40).join("\n");
    assert!(refolded.contains("▸ 4 tool calls") && !refolded.contains("read  a.rs"));

    // Ctrl+O expands everything (verbose view), and pressing Ctrl+O again collapses it back.
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    let verbose = frame::rows(&mut state, 120, 40).join("\n");
    assert!(verbose.contains("c.rs:3"), "ctrl+o shows full tool output: {verbose}");
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    let back = frame::rows(&mut state, 120, 40).join("\n");
    assert!(back.contains("▸ 4 tool calls") && !back.contains("c.rs:3"), "{back}");
}

#[test]
fn thinking_modes_cover_hidden_compact_and_full_verbose() {
    let mut state = session();
    state.view.transcript.push(TranscriptItem::Thinking {
        at: "14:00".to_owned(),
        text: "checking auth flow before editing".to_owned(),
        started_ms: 0,
        ended_ms: Some(1200),
        open: false,
    });
    state.view.transcript.push(TranscriptItem::Reply {
        at: "14:00".to_owned(),
        text: "Done.".to_owned(),
    });

    // Default Compact: single quiet folded line.
    assert_eq!(state.styles.thinking, ThinkingStyle::Compact);
    let compact = frame::rows(&mut state, 100, 24).join("\n");
    assert!(
        compact.contains("▸ thought") && !compact.contains("checking auth flow"),
        "{compact}"
    );

    // Hidden: omitted completely from transcript.
    state.styles.thinking = ThinkingStyle::Hidden;
    let hidden = frame::rows(&mut state, 100, 24).join("\n");
    assert!(
        !hidden.contains("thought") && !hidden.contains("checking auth flow"),
        "{hidden}"
    );

    // Full (verbose): stays expanded even after thinking ends.
    state.styles.thinking = ThinkingStyle::Full;
    let full = frame::rows(&mut state, 100, 24).join("\n");
    assert!(full.contains("checking auth flow"), "{full}");
}

#[test]
fn slash_commands_cycle_and_save_thinking_and_transcript_settings() {
    let mut state = session();
    assert_eq!(state.transcript, TranscriptMode::Compact);
    state.run_command(CommandId::TranscriptMode);
    assert_eq!(state.transcript, TranscriptMode::Detailed);
    assert!(
        state
            .pending_actions
            .contains(&UiAction::Save(vec![Setting::Transcript(TranscriptMode::Detailed)]))
    );

    state.pending_actions.clear();
    let before = state.styles.thinking;
    state.run_command(CommandId::ThinkingDisplay);
    assert_ne!(state.styles.thinking, before);
    assert!(
        state
            .pending_actions
            .contains(&UiAction::Save(vec![Setting::Styles(state.styles.clone())]))
    );
}
