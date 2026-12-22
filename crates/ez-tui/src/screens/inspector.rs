//! The right panel: what is happening now. The numbers of the session are in the bar under the prompt.

use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{Segs, clip, lr, put_segs, rounded_box};
use crate::store::{AppState, TranscriptItem};
use crate::theme::{Hue, Palette};

/// Draws the panes from the top while they fit.
pub(super) fn draw(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_now(buf, area, state, pal);
}

/// What the session is doing. Returns the rows it took.
fn draw_now(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) -> u16 {
    let (word, hue) = match state.view.member_state {
        MemberState::Idle => ("ready", Hue::Line),
        MemberState::Thinking => ("thinking", Hue::Vio),
        MemberState::Tool => ("working", Hue::Ok),
        MemberState::NeedsYou => ("needs you", Hue::Acc),
    };
    let active = state.view.is_busy();
    let edge = if active { pal.fg(pal.hue_color(hue)) } else { pal.rule() };
    let word_style = if active {
        edge.add_modifier(Modifier::BOLD)
    } else {
        pal.dim()
    };
    let width = usize::from(area.width.saturating_sub(4));
    let turns = vec![
        ("turn ".to_owned(), pal.dim()),
        (state.view.turns().to_string(), pal.ink()),
    ];
    let mut rows: Vec<Segs> = Vec::new();
    if active {
        if let Some(step) = running_step(state) {
            rows.push(vec![(clip(&step, width), pal.text())]);
        }
        rows.push(lr(Vec::new(), turns, width, pal));
    } else {
        let failed = matches!(state.view.transcript.last(), Some(TranscriptItem::Error { .. }));
        let (label, style) = if failed {
            ("provider error", pal.err())
        } else {
            ("your turn", pal.dim())
        };
        rows.push(lr(
            vec![("· ".to_owned(), pal.line()), (label.to_owned(), style)],
            turns,
            width,
            pal,
        ));
    }
    let height = rows.len() as u16 + 2;
    if height > area.height {
        return 0;
    }
    let pane = Rect::new(area.x, area.y, area.width, height);
    let title = [("now", pal.dim()), (" · ", pal.line()), (word, word_style)];
    let inner = rounded_box(buf, pane, edge, pal.ink(), &title, &[]);
    for (row, y) in rows.iter().zip(inner.y..) {
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(2), row);
    }
    height
}

/// The tool call that is running, as its command, file or search.
fn running_step(state: &AppState) -> Option<String> {
    state.view.transcript.iter().rev().find_map(|item| match item {
        TranscriptItem::Tool { arg, output: None, .. } => Some(arg.clone()),
        _ => None,
    })
}
