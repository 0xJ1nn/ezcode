//! Prompt growth, scrolling, longest-paste folding and tall prompt snapshots.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{ModelId, SessionAction, UiAction};
use ez_tui::input::{handle_key, handle_mouse, handle_paste};
use ez_tui::prompt;
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen, TranscriptItem};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn state() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "fake".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/demo", model);
    state.view.transcript = vec![TranscriptItem::User {
        id: "m-1".to_owned(),
        at: "14:02".to_owned(),
        text: "Make webhook retries safe.".to_owned(),
        steer: false,
    }];
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::NONE));
}

fn shift_enter(state: &mut AppState) {
    handle_key(state, KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
}

fn type_text(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        if ch == '\n' {
            shift_enter(state);
        } else {
            press(state, KeyCode::Char(ch));
        }
    }
}

fn buffer_text(buf: &Buffer) -> String {
    let mut lines = Vec::with_capacity(usize::from(buf.area.height));
    for y in 0..buf.area.height {
        let mut line = String::with_capacity(usize::from(buf.area.width));
        for x in 0..buf.area.width {
            line.push_str(buf.cell((x, y)).map_or(" ", |c| c.symbol()));
        }
        lines.push(line);
    }
    lines.join("\n")
}

fn render_text(state: &mut AppState, w: u16, h: u16) -> String {
    let backend = TestBackend::new(w, h);
    let mut buf = backend.buffer().clone();
    render(&mut buf, Rect::new(0, 0, w, h), state);
    buffer_text(&buf)
}

fn prompt_box_height(state: &mut AppState, w: u16, h: u16) -> usize {
    let backend = TestBackend::new(w, h);
    let mut buf = backend.buffer().clone();
    render(&mut buf, Rect::new(0, 0, w, h), state);
    let text = buffer_text(&buf);
    let mut lines: Vec<&str> = text.lines().collect();
    let ez_row = lines
        .iter()
        .position(|line| line.contains("ez ›"))
        .unwrap_or(lines.len());
    let col = lines
        .get(ez_row)
        .and_then(|line| line.find("ez ›").map(|byte| line[..byte].chars().count()))
        .unwrap_or(0);
    let box_x = col.saturating_sub(2);
    let mut top = ez_row;
    while top > 0 && matches!(lines.get(top), Some(line) if line.chars().nth(box_x) == Some('│')) {
        top -= 1;
    }
    let mut bottom = ez_row;
    while bottom + 1 < lines.len() && matches!(lines.get(bottom), Some(line) if line.chars().nth(box_x) == Some('│'))
    {
        bottom += 1;
    }
    let _ = &mut lines;
    bottom.saturating_sub(top) + 1
}

#[test]
fn starts_with_room_for_two_lines_and_grows_to_the_cap() {
    for (w, h) in [(80_u16, 24_u16), (120, 40), (160, 48)] {
        let mut state = state();
        let initial = prompt_box_height(&mut state, w, h);
        assert_eq!(initial, 4, "{w}x{h} starts at two lines plus borders");
        let cap = 6usize.max(usize::from(h / 3));
        let mut previous = initial;
        for line in 0..(cap + 6) {
            if line > 0 {
                shift_enter(&mut state);
            }
            type_text(&mut state, &format!("line {line}"));
            render_text(&mut state, w, h);
            let height = prompt_box_height(&mut state, w, h);
            let expected = (line + 1).clamp(2, cap) + 2;
            assert_eq!(height, expected, "{w}x{h} after line {line}");
            assert!(height <= cap + 2, "{w}x{h} exceeded cap");
            assert!(height >= previous || line >= cap);
            previous = height;
        }
        assert_eq!(previous, cap + 2, "{w}x{h} reached cap");
    }
}

#[test]
fn caret_is_always_inside_the_visible_prompt() {
    let mut state = state();
    type_text(
        &mut state,
        "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu ni xi omicron pi rho sigma tau upsilon phi chi psi omega naïve 日本語",
    );
    for (w, h) in [(80_u16, 24_u16), (120, 40), (160, 48)] {
        let box_width = if w >= 140 {
            w - 58
        } else if w >= 100 {
            w - 31
        } else {
            w
        };
        for cursor in 0..=state.view.input.chars().count() {
            state.view.input_cursor = cursor;
            render_text(&mut state, w, h);
            let lay = prompt::layout(&state, box_width, h);
            assert!(lay.wrapped.row >= lay.off, "caret above view at {cursor}");
            assert!(lay.wrapped.row < lay.off + lay.view, "caret below view at {cursor}");
            assert!(
                lay.wrapped.col <= usize::from(lay.wrap_width),
                "caret past wrap at {cursor}"
            );
            assert!(
                7 + lay.wrapped.col < usize::from(box_width) - 1,
                "caret outside box at {cursor}"
            );
        }
    }
}

#[test]
fn up_and_down_move_between_wrapped_rows_then_history() {
    let mut state = state();
    type_text(&mut state, &"word ".repeat(30));
    render_text(&mut state, 80, 24);
    press(&mut state, KeyCode::Home);
    assert_eq!(state.view.input_cursor, 0);
    press(&mut state, KeyCode::Down);
    assert!(state.view.input_cursor > 0, "down moves to the next wrapped row");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input_cursor, 0);
    press(&mut state, KeyCode::Enter);
    type_text(&mut state, "second");
    press(&mut state, KeyCode::Enter);
    render_text(&mut state, 80, 24);
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "second");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "word ".repeat(30).trim_end());
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "second");
    press(&mut state, KeyCode::Down);
    assert!(state.view.input.is_empty());
}

#[test]
fn a_48_line_paste_shows_a_tag_and_submits_every_line() {
    let full: String = (1..=48).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    let mut state = state();
    handle_paste(&mut state, &full);
    let text = render_text(&mut state, 120, 40);
    assert!(text.contains("[pasted 48 lines]"), "{text}");
    assert_eq!(state.view.pastes.len(), 1);
    press(&mut state, KeyCode::Enter);
    assert!(matches!(
        state.pending_actions.last(),
        Some(UiAction::Session(_, SessionAction::Prompt(prompt))) if prompt == &full
    ));
}

#[test]
fn clicking_a_tag_opens_the_full_text_in_the_prompt() {
    let full: String = (1..=48).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    let mut state = state();
    handle_paste(&mut state, &full);
    render_text(&mut state, 120, 40);
    let rect = state
        .hits
        .iter()
        .find(|hit| hit.target.starts_with("prompt:paste:"))
        .map(|hit| hit.rect);
    assert!(rect.is_some(), "tag is clickable");
    if let Some(rect) = rect {
        handle_mouse(
            &mut state,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x + rect.width / 2,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            },
        );
    }
    assert_eq!(state.view.input, full);
    assert!(state.view.pastes.is_empty());
}

fn snapshot(name: &str, state: &mut AppState, w: u16, h: u16) {
    let dir = format!("{}/tests/snapshots", env!("CARGO_MANIFEST_DIR"));
    let _ = std::fs::create_dir_all(&dir);
    let text = render_text(state, w, h);
    let path = format!("{dir}/{name}.txt");
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !std::path::Path::new(&path).exists() {
        let _ = std::fs::write(&path, format!("{text}\n"));
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(text, expected.trim_end_matches('\n'), "{name}");
}

#[test]
fn tall_prompt_snapshots() {
    let long = "Add billing webhooks for Stripe.\n\nRules:\n- verify the signature before you parse the body\n- store the event id before any work\n- mark the invoice paid only once\n\nTests I want:\n- a replayed event charges once\n- a bad signature gets a 400";
    for (w, h, name) in [
        (80_u16, 24_u16, "prompt_tall_80x24_void"),
        (120, 40, "prompt_tall_120x40_void"),
    ] {
        let mut state = state();
        type_text(&mut state, long);
        snapshot(name, &mut state, w, h);
    }
}

#[test]
fn up_and_down_step_over_a_folded_paste_where_it_is_drawn() {
    let mut state = state();
    let log = (1..=48).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
    handle_paste(&mut state, &log);
    type_text(&mut state, " after\ntwenty columns along");
    render_text(&mut state, 100, 30);
    let end = state.view.input_cursor;
    press(&mut state, KeyCode::Up);
    // Column 20 of `[pasted 48 lines] after` is the `t`: the tag counts as one, then ` af`.
    assert_eq!(state.view.input_cursor, 4);
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input_cursor, end);
}

#[test]
fn a_sent_message_keeps_its_line_breaks() {
    let mut state = state();
    state.view.transcript = vec![TranscriptItem::User {
        id: "m-1".to_owned(),
        at: "14:02".to_owned(),
        text: "Rules:\n- verify first\n\n  indented".to_owned(),
        steer: false,
    }];
    let text = render_text(&mut state, 100, 30);
    let rows: Vec<&str> = text.lines().collect();
    let first = rows.iter().position(|row| row.contains("› Rules:")).unwrap_or_default();
    assert!(rows[first + 1].contains("  - verify first"), "{text}");
    assert!(rows[first + 3].contains("    indented"), "{text}");
}
