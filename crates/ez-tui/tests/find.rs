//! Finding text in a session.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::ModelId;
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, Screen, TranscriptItem};

mod frame;
mod shots;

/// Forty notes, `markPaid` in the 5th and 30th, and in line 20 of a folded output.
fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    for n in 1..=40 {
        let text = if n == 5 || n == 30 {
            format!("note {n} calls markPaid here")
        } else {
            format!("note {n}")
        };
        state.view.transcript.push(TranscriptItem::note(text));
    }
    let output: String = (1..=25)
        .map(|n| {
            if n == 20 {
                "  row = MARKPAID(inv)\n".to_owned()
            } else {
                format!("  line {n}\n")
            }
        })
        .collect();
    let tool = TranscriptItem::Tool {
        call_id: "c-1".to_owned(),
        at: "14:02:00".to_owned(),
        name: "shell".to_owned(),
        arg: "cat billing.ts".to_owned(),
        output: Some(output),
        failed: false,
        started_ms: 0,
        ended_ms: Some(1),
        open: false,
    };
    state.view.transcript.insert(10, tool);
    state
}

fn write(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        handle_key(state, KeyEvent::from(KeyCode::Char(ch)));
    }
}

fn enter(state: &mut AppState, modifiers: KeyModifiers) -> String {
    handle_key(state, KeyEvent::new(KeyCode::Enter, modifiers));
    frame::rows(state, 120, 30).join("\n")
}

#[test]
fn every_match_can_be_gone_to_folded_ones_too() {
    let mut state = session();
    state.run_command(CommandId::Find);
    write(&mut state, "markpaid");
    let last = frame::rows(&mut state, 120, 30).join("\n");
    assert!(last.contains("3 of 3") && last.contains("note 30 calls"), "{last}");
    shots::snapshot_screen("find", &mut state, 120, 30);
    let first = enter(&mut state, KeyModifiers::NONE);
    assert!(first.contains("1 of 3") && first.contains("note 5 calls"), "{first}");
    let second = enter(&mut state, KeyModifiers::NONE);
    assert!(second.contains("2 of 3") && second.contains("MARKPAID"), "{second}");
    let back = enter(&mut state, KeyModifiers::SHIFT);
    assert!(back.contains("1 of 3"), "{back}");
}

#[test]
fn escape_closes_it_and_the_view_stays() {
    let mut state = session();
    state.run_command(CommandId::Find);
    write(&mut state, "note 5");
    let _ = frame::rows(&mut state, 120, 30);
    let scroll = state.view.scroll;
    assert!(scroll > 0);
    handle_key(&mut state, KeyEvent::from(KeyCode::Esc));
    let rows = frame::rows(&mut state, 120, 30).join("\n");
    assert!(state.find.is_none() && !rows.contains("of 1"));
    assert_eq!(state.view.scroll, scroll);
    write(&mut state, "x");
    assert_eq!(state.view.input, "x", "typing goes to the prompt again");
}

#[test]
fn nothing_found_says_so() {
    let mut state = session();
    state.run_command(CommandId::Find);
    write(&mut state, "zzz");
    let rows = frame::rows(&mut state, 120, 30).join("\n");
    assert!(rows.contains("no matches"), "{rows}");
    assert!(enter(&mut state, KeyModifiers::NONE).contains("no matches"));
}
