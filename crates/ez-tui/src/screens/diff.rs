//! The diff viewer: every file the session changed, and what changed in it.

use ez_protocol::FileKind;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, ScrollMetrics, button, fill, put_center, put_right, put_segs, put_str, scrollbar, select_row};
use crate::screens::diff_rows_view::{ScreenRow, lay_out};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::{AppState, FileDiff};
use crate::theme::{Hue, Palette};

/// Cells the list of files takes.
const LIST: u16 = 34;

/// Draws the viewer. Narrow windows leave the list out; tab still goes through the files.
pub fn draw_diff(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[("↑↓", "scroll", "key:move"), ("esc", "back", "key:back")],
        state,
        pal,
    );
    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 2);
    if state.view.changes.files.is_empty() {
        Pane::new(Hue::Warn, &[("changes", pal.ink_bold())]).draw(buf, body, pal);
        let y = body.y + body.height / 2;
        put_center(buf, body.x, body.width, y - 1, &[("No changes yet.", pal.ink())]);
        let hint = "Edits show here as they happen.";
        put_center(buf, body.x, body.width, y + 1, &[(hint, pal.dim())]);
        return;
    }
    let list = if area.width >= 100 { LIST } else { 0 };
    if list > 0 {
        draw_list(buf, Rect::new(body.x, body.y, list, body.height), state, pal);
    }
    let pane = Rect::new(body.x + list, body.y, body.width - list, body.height);
    draw_file(buf, pane, state, pal);
}

fn draw_list(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let changes = &state.view.changes;
    let count = format!(" · {}", changes.files.len());
    let approved = format!("{} of {} approved", changes.approved.len(), changes.files.len());
    let title = [("files", pal.ink_bold()), (&count, pal.dim())];
    let inner = Pane::new(Hue::Warn, &title)
        .right(&[(&approved, pal.dim())])
        .draw(buf, area, pal);
    let view = usize::from(inner.height.saturating_sub(2)).max(1);
    let first = changes.open.saturating_sub(view - 1);
    let mut hits = Vec::new();
    for (row, (index, entry)) in (0_u16..).zip(changes.files.iter().enumerate().skip(first).take(view)) {
        let y = inner.y + 1 + row;
        let open = index == changes.open;
        if open {
            select_row(buf, inner.x, y, inner.width, pal);
        }
        let approved = changes.approved.contains(&entry.file.path);
        let (sign, hue) = match (approved, open) {
            (true, _) => ("✓", pal.ok()),
            (false, true) => ("●", pal.acc()),
            (false, false) => ("○", pal.dim()),
        };
        let counts = counts(entry);
        let room = usize::from(inner.width).saturating_sub(counts.chars().count() + 6);
        put_str(buf, inner.x + 1, y, 1, sign, hue);
        put_str(
            buf,
            inner.x + 3,
            y,
            inner.width,
            &path_end(&entry.file.path, room),
            pal.ink(),
        );
        put_right(buf, inner.right().saturating_sub(1), y, &[(&counts, pal.dim())]);
        hits.push((Rect::new(inner.x, y, inner.width, 1), format!("diff:file:{index}")));
    }
    for (rect, target) in hits {
        state.add_hit(rect, target);
    }
}

fn draw_file(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let Some(entry) = state.view.changes.current().cloned() else {
        return;
    };
    let split = state.split_diff && area.width >= 80;
    let width = usize::from(area.width.saturating_sub(5));
    let rows = lay_out(&entry.diff, width, split, pal);
    let hunks: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.hunk)
        .map(|(at, _)| at)
        .collect();
    let view = usize::from(area.height.saturating_sub(6)).max(1);
    let top = state.view.changes.top.min(rows.len().saturating_sub(view));
    let at_end = top > 0 && top + view >= rows.len();
    let reached = |at: &&usize| at_end || **at <= top + 1;
    let current = hunks.iter().filter(reached).count().max(1);
    let place = match hunks.len() {
        0 => String::new(),
        count => format!("hunk {current} of {count}"),
    };
    let counts = format!("  {}", counts(&entry));
    let note = if entry.changed_outside {
        "  changed outside ez since"
    } else {
        ""
    };
    let path = path_end(&entry.file.path, usize::from(area.width).saturating_sub(40).max(12));
    let title = [
        (path.as_str(), pal.ink_bold()),
        (&counts, pal.dim()),
        (note, pal.warn()),
    ];
    let inner = Pane::new(Hue::Warn, &title)
        .right(&[(&place, pal.dim())])
        .draw(buf, area, pal);
    for (row, y) in rows.iter().skip(top).take(view).zip(inner.y + 1..) {
        draw_row(buf, Rect::new(inner.x + 1, y, width as u16, 1), row);
    }
    let metrics = ScrollMetrics {
        total: rows.len(),
        view,
        off: top,
    };
    scrollbar(buf, area.right() - 1, inner.y + 1, view as u16, metrics, pal);
    state.view.changes.top = top;
    state.diff_hunks = hunks;
    draw_buttons(buf, inner.x + 1, inner.bottom().saturating_sub(1), state, &entry, pal);
}

fn draw_row(buf: &mut Buffer, area: Rect, row: &ScreenRow) {
    let width = match row.halves.len() {
        2 => area.width.saturating_sub(1) / 2,
        _ => area.width,
    };
    for ((segs, surface), x) in row.halves.iter().zip([area.x, area.x + width + 1]) {
        let base = surface.map(|color| ratatui::style::Style::default().bg(color));
        if let Some(base) = base {
            fill(buf, Rect::new(x, area.y, width, 1), base);
        }
        let segs: Vec<_> = segs
            .iter()
            .map(|(text, style)| (text.clone(), base.map_or(*style, |base| style.patch(base))))
            .collect();
        put_segs(buf, x, area.y, width, &segs);
    }
}

fn draw_buttons(buf: &mut Buffer, x: u16, y: u16, state: &mut AppState, entry: &FileDiff, pal: Palette) {
    let narrow = buf.area.width < 80;
    let approved = state.view.changes.approved.contains(&entry.file.path);
    let approve = match (approved, narrow) {
        (true, true) => "take back",
        (true, false) => "take back approval",
        (false, true) => "approve",
        (false, false) => "approve file",
    };
    let layout = if state.split_diff { "one column" } else { "two columns" };
    let buttons = [
        ("a", approve, "diff:approve"),
        ("b", if narrow { "back" } else { "send back" }, "diff:back"),
        ("tab", if narrow { "next" } else { "next file" }, "diff:next"),
        ("s", layout, "diff:split"),
    ];
    let gap = if narrow { 1 } else { 2 };
    let mut x = x;
    for (index, (key, label, target)) in buttons.into_iter().enumerate() {
        let end = button(buf, x, y, key, label, index == 0, pal);
        state.add_hit(Rect::new(x, y, end.saturating_sub(x), 1), target);
        x = end + gap;
    }
}

/// `+18 −4`, leaving out a side that is zero.
pub(super) fn counts(entry: &FileDiff) -> String {
    let file = &entry.file;
    match (file.kind, file.added, file.removed) {
        (FileKind::Deleted, ..) => "deleted".to_owned(),
        (_, added, 0) => format!("+{added}"),
        (_, 0, removed) => format!("−{removed}"),
        (_, added, removed) => format!("+{added} −{removed}"),
    }
}

/// The end of a path says more than its start.
pub(super) fn path_end(path: &str, room: usize) -> String {
    let letters: Vec<char> = path.chars().collect();
    if letters.len() <= room {
        return path.to_owned();
    }
    let tail: String = letters[letters.len() - room.saturating_sub(1)..].iter().collect();
    // Cut between two folders when one starts inside what is left.
    let tail = tail.find('/').map_or(tail.as_str(), |at| &tail[at..]);
    format!("…{tail}")
}
