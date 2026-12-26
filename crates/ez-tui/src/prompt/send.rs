//! The ways to send a message while a turn runs, set into the prompt's bottom edge.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::put_str;
use crate::prompt::wrap::cells;
use crate::store::{AppState, Send};
use crate::theme::Palette;

type Part = (String, &'static str, Style);

/// The cells the buttons take at the right end of the edge.
pub(super) fn width(state: &AppState, pal: Palette) -> usize {
    parts(state, pal).iter().map(|(text, ..)| cells(text)).sum::<usize>() + 3
}

/// What Enter does as a filled button, and the other ways beside it.
fn parts(state: &AppState, pal: Palette) -> Vec<Part> {
    let [enter, other] = Send::by_choice(state.while_working);
    let label = |send: Send| match send {
        Send::Queue => ("queue", "queue:send", pal.acc()),
        Send::Steer => ("steer", "queue:send:steer", pal.warn()),
        Send::SteerNow => ("steer now", "queue:send:now", pal.warn()),
    };
    let (word, target, hue) = label(enter);
    let bold = Modifier::BOLD;
    let mut parts = vec![(
        format!(" ⏎ {word} "),
        target,
        hue.add_modifier(Modifier::REVERSED | bold),
    )];
    for send in [other, Send::SteerNow] {
        let (word, target, hue) = label(send);
        parts.push((format!("  {word}"), target, hue.add_modifier(bold)));
    }
    parts
}

/// Draws the buttons and makes them clickable.
pub(super) fn draw(buf: &mut Buffer, edge: Rect, state: &mut AppState, pal: Palette) {
    let mut x = edge.right().saturating_sub(width(state, pal) as u16);
    x = put_str(buf, x, edge.y, 1, " ", pal.text());
    for (text, target, style) in parts(state, pal) {
        let end = put_str(buf, x, edge.y, edge.width, &text, style);
        state.add_hit(Rect::new(x, edge.y, end - x, 1), target);
        x = end;
    }
    put_str(buf, x, edge.y, 1, " ", pal.text());
}
