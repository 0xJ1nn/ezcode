//! Typing never answers a question by accident, and nothing the call would do is hidden.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::{ApprovalReply, Question};
use ez_protocol::{MemberState, ModelId};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::screens::render;
use ez_tui::store::{AppState, PendingApproval, Screen, SessionAction, UiAction};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::{Value, json};

fn asking(name: &str, target: &str, input: &Value, untrusted: bool) -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "/work", model);
    state.view.member_state = MemberState::NeedsYou;
    state.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: Question::new(name, target, input, untrusted),
        open: false,
    });
    state
}

fn shell(command: &str) -> AppState {
    asking("shell", command, &Value::Null, false)
}

fn send(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        handle_key(state, KeyEvent::from(KeyCode::Char(ch)));
        assert!(state.pending_actions.is_empty(), "typing {text} acted at {ch}");
    }
    handle_key(state, KeyEvent::from(KeyCode::Enter));
}

fn draw(state: &mut AppState) -> Vec<String> {
    let area = Rect::new(0, 0, 120, 40);
    let mut buf = Buffer::empty(area);
    render(&mut buf, area, state);
    let cell = |x, y| buf.cell((x, y)).map_or(" ", |cell| cell.symbol());
    (0..area.height)
        .map(|y| (0..area.width).map(|x| cell(x, y)).collect())
        .collect()
}

#[test]
fn a_letter_and_enter_answers() {
    for (letter, reply) in [
        ("y", ApprovalReply::AllowOnce),
        ("a", ApprovalReply::AllowAlways),
        ("n", ApprovalReply::Deny),
    ] {
        let mut state = shell("ls");
        let id = state.view.id.clone();
        send(&mut state, letter);
        assert_eq!(
            state.pending_actions,
            [UiAction::Session(id, SessionAction::Approve(1, reply))]
        );
        assert!(state.view.pending_approval.is_none() && state.view.input.is_empty());
    }
}

#[test]
fn a_sentence_refuses_and_tells_the_model_what_to_do_instead() {
    for text in ["actually, don't", "yes but use tabs", "no, use the helper"] {
        let mut state = shell("ls");
        let id = state.view.id.clone();
        send(&mut state, text);
        assert_eq!(
            state.pending_actions,
            [UiAction::Session(
                id,
                SessionAction::Approve(1, ApprovalReply::Reply(text.to_owned()))
            )]
        );
    }
}

#[test]
fn enter_on_an_empty_prompt_answers_nothing() {
    let mut state = shell("ls");
    send(&mut state, "");
    assert!(state.pending_actions.is_empty() && state.view.pending_approval.is_some());
}

#[test]
fn always_is_off_for_untrusted_content() {
    let mut state = asking("shell", "ls", &Value::Null, true);
    send(&mut state, "a");
    assert!(state.pending_actions.is_empty() && state.view.pending_approval.is_some());
    assert!(!draw(&mut state).iter().any(|row| row.contains(" a  always")));
}

#[test]
fn a_long_command_says_what_it_hides_and_details_shows_all_of_it() {
    let command = (1..=12).map(|n| format!("step {n}")).collect::<Vec<_>>().join("\n");
    let mut state = shell(&command);
    let shown = draw(&mut state).join("\n");
    assert!(shown.contains("step 6") && !shown.contains("step 7"), "{shown}");
    assert!(shown.contains("6 more lines, d shows them"), "{shown}");
    send(&mut state, "d");
    let shown = draw(&mut state).join("\n");
    assert!(shown.contains("step 12") && !shown.contains("more line"), "{shown}");
}

#[test]
fn an_edit_shows_the_change_it_asks_for() {
    let edit = json!({ "edits": [{ "old": "let a = 1;", "new": "let a = 2;" }] });
    let shown = draw(&mut asking("edit", "src/lib.rs", &edit, false)).join("\n");
    for part in ["wants to edit  src/lib.rs", "- let a = 1;", "+ let a = 2;", "in /work"] {
        assert!(shown.contains(part), "{part}\n{shown}");
    }
}

#[test]
fn the_buttons_can_be_clicked_where_they_are_drawn() {
    for (word, reply) in [
        ("allow once", ApprovalReply::AllowOnce),
        (" always ", ApprovalReply::AllowAlways),
        (" no ", ApprovalReply::Deny),
    ] {
        let mut state = shell("ls");
        let id = state.view.id.clone();
        let rows = draw(&mut state);
        let row = rows
            .iter()
            .position(|row| row.contains("allow once"))
            .unwrap_or_default();
        let byte = rows[row].find(word).unwrap_or_default();
        let column = rows[row][..byte].chars().count() + 1;
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: column as u16,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        };
        handle_mouse(&mut state, click);
        assert_eq!(
            state.pending_actions,
            [UiAction::Session(id, SessionAction::Approve(1, reply))],
            "{word}"
        );
    }
}
