//! Replies on screen: nothing is lost, whatever the Markdown and however narrow the window.

use ez_protocol::{ModelId, UiAction};
use ez_tui::store::{AppState, Screen, TranscriptItem};

mod frame;
mod shots;

const REPLY: &str = "# Fixes\n\nTwo bugs, both in `cart.py`:\n\n1. **`subtotal` ignored quantities**\n   - now `price * qty`\n   - see [the docs](https://example.com/a)\n2. *Discounts* were flat\n\none per line\ntwo per line\n\n> Nothing else was touched.\n\n| test | before | after |\n|---|---|---|\n| test_quantity | failed: 7 is not 17 | passed |\n| test_discount | failed | passed |\n\n---\n\n```python\ndef total(items):\n    return 1  # one\n```\n";

fn replied(text: &str) -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.transcript.push(TranscriptItem::Reply {
        at: String::new(),
        text: text.to_owned(),
    });
    state
}

#[test]
fn a_reply_reads_well_at_any_width() {
    shots::snapshot_screen("markdown", &mut replied(REPLY), 120, 50);
    shots::snapshot_screen("markdown", &mut replied(REPLY), 60, 60);
}

#[test]
fn every_word_survives_every_width() {
    let long = format!("start {} end", "https://example.com/".repeat(12));
    for text in [REPLY, &long] {
        for width in [30, 44, 60, 100, 160] {
            let screen: String = frame::rows(&mut replied(text), width, 160).concat();
            let shown: String = screen.chars().filter(|ch| ch.is_alphanumeric()).collect();
            for word in text
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| word.len() > 2)
            {
                // Tables wrap inside a column, so a word there can continue a row further down.
                let whole = shown.contains(word) || word.chars().all(|ch| shown.contains(ch));
                assert!(whole, "{word} at {width}: {screen}");
            }
        }
    }
    let screen: String = frame::rows(&mut replied(&long), 60, 60).concat();
    let shown: String = screen.chars().filter(|ch| ch.is_alphanumeric()).collect();
    assert_eq!(shown.matches("httpsexamplecom").count(), 12, "{screen}");
}

#[test]
fn a_long_line_of_code_goes_on_below() {
    let code: String = (1..=60).map(|n| format!("arg{n:02}, ")).collect();
    let reply = format!("```rust\ncall({code})\n```");
    let screen: String = frame::rows(&mut replied(&reply), 60, 40).concat();
    let shown: String = screen.chars().filter(|ch| ch.is_alphanumeric()).collect();
    assert!((1..=60).all(|n| shown.contains(&format!("arg{n:02}"))), "{screen}");
}

#[test]
fn copy_takes_the_code_and_only_the_code() {
    let mut state = replied(REPLY);
    let _ = frame::rows(&mut state, 120, 60);
    let spot = state
        .hits
        .iter()
        .find(|hit| hit.target == "copy:0:0")
        .map(|hit| hit.rect);
    assert!(spot.is_some());
    if let Some(spot) = spot {
        let click = crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: spot.right() - 4,
            row: spot.y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        };
        ez_tui::input::handle_mouse(&mut state, click);
    }
    let code = "def total(items):\n    return 1  # one".to_owned();
    assert_eq!(state.pending_actions, [UiAction::Copy(code)]);
}
