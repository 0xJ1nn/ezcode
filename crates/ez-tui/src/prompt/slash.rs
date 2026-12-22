//! The slash command list drawn above the prompt.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::{CommandSpec, slash_matches};
use crate::kit::{ScrollMetrics, fill, pad, put_segs, put_str, rounded_box, scrollbar};
use crate::store::AppState;
use crate::theme::Palette;

/// Returns the slash query when the whole prompt is `/` followed by word characters.
pub fn query(input: &str) -> Option<&str> {
    let rest = input.strip_prefix('/')?;
    if rest.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-') {
        Some(rest)
    } else {
        None
    }
}

/// Returns matching commands when the slash list should be open for `state`.
pub fn candidates(state: &AppState) -> Vec<&'static CommandSpec> {
    if state.view.slash_closed {
        return Vec::new();
    }
    let Some(q) = query(&state.view.input) else {
        return Vec::new();
    };
    slash_matches(q)
}

/// Draws the list of matching commands above the prompt at `prompt_top`.
pub fn draw(buf: &mut Buffer, x: u16, prompt_top: u16, width: u16, state: &mut AppState, pal: Palette) {
    let all = candidates(state);
    if all.is_empty() {
        return;
    }
    let rows = 8usize.min(all.len()).min(prompt_top.saturating_sub(5) as usize);
    if rows == 0 {
        return;
    }
    let bw = 70u16.min(width.saturating_sub(2));
    if bw < 12 {
        return;
    }
    let k = state.view.slash_pick.min(all.len().saturating_sub(1));
    let max_off = all.len().saturating_sub(rows);
    let off = if k + 1 > rows { (k + 1 - rows).min(max_off) } else { 0 };
    let bx = x + 1;
    let by = prompt_top.saturating_sub(rows as u16 + 2);
    let count = format!("{} of {}", k + 1, all.len());
    rounded_box(
        buf,
        Rect::new(bx, by, bw, rows as u16 + 2),
        pal.line(),
        pal.ink(),
        &[("commands", pal.ink_bold())],
        &[(&count, pal.line())],
    );
    for (i, cmd) in all.iter().skip(off).take(rows).enumerate() {
        let row_y = by + 1 + i as u16;
        let selected = off + i == k;
        if selected {
            fill(
                buf,
                Rect::new(bx + 1, row_y, bw.saturating_sub(2), 1),
                pal.text().bg(pal.s2),
            );
            put_str(buf, bx + 1, row_y, 1, "›", pal.acc_bold().bg(pal.s2));
        }
        let name = pad(cmd.slash, 12);
        let (name_style, desc_style) = if selected {
            (pal.ink_bold().bg(pal.s2), pal.text().bg(pal.s2))
        } else {
            (pal.cyan(), pal.dim())
        };
        put_segs(
            buf,
            bx + 2,
            row_y,
            bw.saturating_sub(4),
            &[(name, name_style), (cmd.description.to_owned(), desc_style)],
        );
        state.add_hit(
            Rect::new(bx + 1, row_y, bw.saturating_sub(2), 1),
            format!("slash:{}", cmd.slash),
        );
    }
    scrollbar(
        buf,
        bx + bw.saturating_sub(1),
        by + 1,
        rows as u16,
        ScrollMetrics {
            total: all.len(),
            view: rows,
            off,
        },
        pal,
    );
}

/// Returns the command currently selected in the slash list.
pub fn selected(state: &AppState) -> Option<&'static CommandSpec> {
    let all = candidates(state);
    if all.is_empty() {
        return None;
    }
    let k = state.view.slash_pick.min(all.len().saturating_sub(1));
    all.get(k).copied()
}
