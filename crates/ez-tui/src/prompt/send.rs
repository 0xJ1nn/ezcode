//! The ways to send a message while a turn runs, set into the prompt's bottom edge.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::put_str;
use crate::prompt::wrap::cells;
use crate::store::{AppState, Send};
use crate::theme::Palette;

/// Draws what Enter does as a filled button, and the other ways beside it.
pub(super) fn draw(buf: &mut Buffer, edge: Rect, state: &mut AppState, pal: Palette) {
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
    let total: usize = parts.iter().map(|(text, ..)| cells(text)).sum();
    let mut x = edge.right().saturating_sub(total as u16 + 3);
    x = put_str(buf, x, edge.y, 1, " ", pal.text());
    for (text, target, style) in parts {
        let end = put_str(buf, x, edge.y, edge.width, &text, style);
        state.add_hit(Rect::new(x, edge.y, end - x, 1), target);
        x = end;
    }
    put_str(buf, x, edge.y, 1, " ", pal.text());
}
