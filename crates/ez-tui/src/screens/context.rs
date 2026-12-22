//! What fills the model's context, largest first.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{button, fmt_percent, fmt_short, put_center, put_meter, put_right, put_segs, put_str, rounded_box};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::{AppState, TranscriptItem};
use crate::theme::Palette;

/// Draws the context as parts of the whole. The whole is what the provider counted; the parts are
/// estimated from their length, and say so.
pub fn draw_context(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [("c", "compact", "ctx:compact"), ("esc", "back", "key:back")];
    draw_keys(buf, area, &keys, state, pal);
    let used = state.view.context_tokens;
    let title = match state.context_window() {
        Some(window) => format!(" · {} of {}", fmt_short(used), fmt_short(window)),
        None => format!(" · {}", fmt_short(used)),
    };
    let model = state.model_name().to_owned();
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("context", pal.ink_bold()), (&title, pal.dim())],
        &[(&model, pal.dim())],
    );
    if used == 0 {
        let y = inner.y + inner.height / 2;
        put_center(buf, inner.x, inner.width, y, &[("Nothing in it yet.", pal.ink())]);
        return;
    }
    let mut y = inner.y + 1;
    if let Some(share) = state.context_share() {
        let width = usize::from(inner.width.saturating_sub(12)).min(80);
        let end = put_meter(buf, inner.x + 1, y, share, width, pal);
        let percent = format!(" {}", fmt_percent(share));
        put_str(buf, end, y, 6, &percent, pal.ink_bold());
        y += 2;
    }
    let parts = parts(state);
    let largest = parts.iter().map(|part| part.tokens).max().unwrap_or(1).max(1);
    let narrow = inner.width < 80;
    for part in &parts {
        let row = [
            (format!("{:<14}", part.name), pal.ink_bold()),
            (part.detail.clone(), pal.dim()),
        ];
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(12), &row);
        if !narrow {
            let share = part.tokens as f64 / largest as f64;
            put_meter(
                buf,
                inner.x + 46,
                y,
                share,
                usize::from(inner.width).saturating_sub(60).min(48),
                pal,
            );
        }
        let size = format!("about {}", fmt_short(part.tokens));
        put_right(buf, inner.right().saturating_sub(1), y, &[(&size, pal.text())]);
        y += 1;
    }
    let label = "compact into a summary";
    let end = button(buf, inner.x + 1, y + 1, "c", label, true, pal);
    state.add_hit(
        Rect::new(inner.x + 1, y + 1, end.saturating_sub(inner.x + 1), 1),
        "ctx:compact",
    );
}

struct Part {
    name: &'static str,
    detail: String,
    tokens: u64,
}

fn parts(state: &AppState) -> Vec<Part> {
    let (mut asked, mut said, mut results) = ((0, 0), (0, 0), (0, 0));
    let add = |sum: &mut (u64, u64), text: &str| {
        sum.0 += 1;
        // Four bytes to a token is the usual rule of thumb.
        sum.1 += (text.len() as u64).div_ceil(4);
    };
    for item in state.view.transcript.iter().skip(state.view.context_from) {
        match item {
            TranscriptItem::User { text, .. } => add(&mut asked, text),
            TranscriptItem::Reply { text, .. } => add(&mut said, text),
            TranscriptItem::Tool { arg, output, .. } => {
                add(&mut results, &format!("{arg}{}", output.as_deref().unwrap_or_default()));
            }
            TranscriptItem::Thinking { .. }
            | TranscriptItem::Notice { .. }
            | TranscriptItem::Error { .. }
            | TranscriptItem::TurnEnd { .. } => {}
        }
    }
    let known = asked.1 + said.1 + results.1;
    let part = |name, detail: String, tokens| Part { name, detail, tokens };
    let mut parts = vec![
        part("tools ran", count(results.0, "call"), results.1),
        part(
            "replies",
            if said.0 == 1 {
                "1 reply".to_owned()
            } else {
                format!("{} replies", said.0)
            },
            said.1,
        ),
        part("you", count(asked.0, "message"), asked.1),
        part(
            "instructions",
            "ez, AGENTS.md and the tools".to_owned(),
            state.view.context_tokens.saturating_sub(known),
        ),
    ];
    parts.retain(|part| part.tokens > 0);
    parts.sort_by_key(|part| std::cmp::Reverse(part.tokens));
    parts
}

fn count(number: u64, word: &str) -> String {
    if number == 1 {
        format!("1 {word}")
    } else {
        format!("{number} {word}s")
    }
}
