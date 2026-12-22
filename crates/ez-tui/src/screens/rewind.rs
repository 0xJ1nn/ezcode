//! Rewind: pick the turn that stays, and see what would go back.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{button, clip, pad, put_center, put_segs, put_str, select_row, tint_rect};
use crate::screens::dialogs::center_dialog;
use crate::screens::session::draw_behind;
use crate::store::{AppState, FileEffect, RewindPoint};
use crate::theme::Palette;

/// Draws the dialog over the session.
pub fn draw_rewind(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let dialog = center_dialog(buf, area, 118, 30, "rewind", pal);
    if state.view.rewind_points.len() < 2 {
        let y = dialog.y + dialog.height / 3;
        put_center(buf, dialog.x, dialog.width, y, &[("Nothing to rewind yet.", pal.ink())]);
        let hint = "Each turn becomes a point you can go back to.";
        put_center(buf, dialog.x, dialog.width, y + 2, &[(hint, pal.dim())]);
        return;
    }
    state.selected = state.selected.min(state.view.rewind_points.len() - 1);
    let narrow = dialog.width < 90;
    let list_w = if narrow {
        dialog.width
    } else {
        (dialog.width * 45 / 100).min(46)
    };
    let rows = if narrow { 5 } else { dialog.height.saturating_sub(4) };
    let list = Rect::new(dialog.x + 1, dialog.y + 1, list_w.saturating_sub(1), rows + 1);
    draw_turns(buf, list, state, pal);
    let side = if narrow {
        Rect::new(
            dialog.x + 1,
            list.bottom() + 1,
            dialog.width.saturating_sub(2),
            dialog.bottom().saturating_sub(list.bottom() + 1),
        )
    } else {
        let x = dialog.x + list_w + 3;
        tint_rect(
            buf,
            Rect::new(x - 1, dialog.y, dialog.right().saturating_sub(x) + 1, dialog.height),
            pal.s3,
        );
        Rect::new(
            x,
            dialog.y + 1,
            dialog.right().saturating_sub(x + 1),
            dialog.height.saturating_sub(1),
        )
    };
    let picked = state.view.rewind_points.iter().rev().nth(state.selected);
    let buttons = picked.map(|point| draw_effect(buf, side, state, point, pal));
    for (rect, target) in buttons.unwrap_or_default() {
        state.add_hit(rect, target);
    }
}

fn draw_turns(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    put_str(buf, area.x, area.y, area.width, "turns", pal.dim());
    let view = usize::from(area.height.saturating_sub(1)).max(1);
    let first = state.selected.saturating_sub(view - 1);
    let rows: Vec<(usize, String, String)> = state
        .view
        .rewind_points
        .iter()
        .rev()
        .enumerate()
        .skip(first)
        .take(view)
        .map(|(index, point)| (index, format!("{:>2}  ", point.turn), title(point)))
        .collect();
    for (row, (index, number, label)) in (0_u16..).zip(rows) {
        let y = area.y + 1 + row;
        let picked = index == state.selected;
        let on = |style: ratatui::style::Style| if picked { style.bg(pal.s2) } else { style };
        if picked {
            select_row(buf, area.x, y, area.width, pal);
        }
        let room = usize::from(area.width.saturating_sub(6));
        let segs = [(number, on(pal.dim())), (clip(&label, room), on(pal.ink()))];
        put_segs(buf, area.x + 1, y, area.width.saturating_sub(1), &segs);
        state.add_hit(Rect::new(area.x, y, area.width, 1), format!("rewind:{index}"));
    }
}

fn title(point: &RewindPoint) -> String {
    if point.turn == 0 {
        "before the first message".to_owned()
    } else {
        point.label.clone()
    }
}

fn place(turn: u64) -> String {
    if turn == 0 {
        "the start".to_owned()
    } else {
        format!("turn {turn}")
    }
}

/// Draws what going back would do, and returns its buttons.
fn draw_effect(
    buf: &mut Buffer,
    area: Rect,
    state: &AppState,
    point: &RewindPoint,
    pal: Palette,
) -> Vec<(Rect, &'static str)> {
    let mut y = area.y;
    let mut line = |segs: &[(String, ratatui::style::Style)]| {
        if y < area.bottom() {
            put_segs(buf, area.x, y, area.width, segs);
        }
        y += 1;
    };
    if state.selected == 0 {
        line(&[("the session is here".to_owned(), pal.ink_bold())]);
        line(&[("Pick an earlier turn to go back to it.".to_owned(), pal.dim())]);
        return Vec::new();
    }
    line(&[(format!("back to {}", place(point.turn)), pal.ink_bold())]);
    line(&[]);
    if !point.files.is_empty() {
        line(&[("files go back".to_owned(), pal.dim())]);
        let room = usize::from(area.height.saturating_sub(11)).max(1);
        for (path, effect) in point.files.iter().take(room) {
            let (word, style) = match effect {
                FileEffect::Undone { added, removed } => (format!("+{added} −{removed} undone"), pal.dim()),
                FileEffect::Removed => ("removed".to_owned(), pal.err()),
                FileEffect::Kept => ("stays, changed outside ez".to_owned(), pal.warn()),
            };
            let width = usize::from(area.width).saturating_sub(29).clamp(12, 40);
            line(&[
                (format!("  {} ", pad(&clip(path, width), width)), pal.ink()),
                (word, style),
            ]);
        }
        if point.files.len() > room {
            line(&[(format!("  and {} more", point.files.len() - room), pal.dim())]);
        }
        line(&[]);
    }
    let turns = if state.selected == 1 { "turn" } else { "turns" };
    line(&[("chat goes back".to_owned(), pal.dim())]);
    line(&[(
        format!("  {} {turns} hidden, kept in history", state.selected),
        pal.ink(),
    )]);
    line(&[]);
    line(&[("stays".to_owned(), pal.dim())]);
    line(&[(
        format!("  what commands changed, anything outside {}", state.view.cwd),
        pal.ink(),
    )]);
    line(&[]);
    let label = format!("rewind to {}", place(point.turn));
    let y = y.min(area.bottom().saturating_sub(1));
    let go = button(buf, area.x, y, "⏎", &label, true, pal);
    let end = button(buf, go + 2, y, "esc", "cancel", false, pal);
    vec![
        (Rect::new(area.x, y, go - area.x, 1), "rewind:go"),
        (Rect::new(go + 2, y, end.saturating_sub(go + 2), 1), "key:back"),
    ]
}
