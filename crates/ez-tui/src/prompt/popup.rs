//! The list over the prompt: names on the left, a word about each beside it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Depth, Pane, ScrollMetrics, clip, pad, put_segs, scrollbar, select_row};
use crate::theme::{Hue, Palette};

/// Rows shown at once; the rest scrolls.
const ROWS: usize = 8;

/// What the list holds.
pub(super) struct Popup<'a> {
    pub title: &'a str,
    /// Its colour.
    pub hue: Hue,
    /// Name and what it is.
    pub rows: Vec<(&'a str, &'a str)>,
    pub picked: usize,
    /// Cells the names get, when something follows them.
    pub names: usize,
}

/// Draws the list with its bottom edge on the prompt, and returns each row's place and index.
pub(super) fn draw(buf: &mut Buffer, prompt: Rect, popup: &Popup<'_>, pal: Palette) -> Vec<(Rect, usize)> {
    let count = popup.rows.len();
    let rows = ROWS.min(count).min(usize::from(prompt.y.saturating_sub(5)));
    let width = 70.min(prompt.width.saturating_sub(2));
    if rows == 0 || width < 12 {
        return Vec::new();
    }
    let picked = popup.picked.min(count - 1);
    let first = (picked + 1).saturating_sub(rows);
    let (x, y) = (prompt.x + 1, prompt.y.saturating_sub(rows as u16 + 2));
    let place = format!("{} of {count}", picked + 1);
    let title = [(popup.title, pal.ink_bold())];
    let pane = Rect::new(x, y, width, rows as u16 + 2);
    let right = [(place.as_str(), pal.line())];
    let list = Pane::new(popup.hue, &title).right(&right).depth(Depth::Raised);
    list.draw(buf, pane, pal);
    let mut places = Vec::new();
    for (row, (index, (name, note))) in (y + 1..).zip(popup.rows.iter().enumerate().skip(first).take(rows)) {
        let line = Rect::new(x + 1, row, width - 2, 1);
        let on = index == picked;
        if on {
            select_row(buf, line.x, row, line.width, pal);
        }
        let room = usize::from(width.saturating_sub(4));
        let name = if note.is_empty() {
            clip(name, room)
        } else {
            pad(name, popup.names)
        };
        let styles = if on {
            (pal.ink_bold(), pal.text())
        } else {
            (pal.cyan(), pal.dim())
        };
        let segs = [(name, styles.0), ((*note).to_owned(), styles.1)];
        put_segs(buf, x + 2, row, width.saturating_sub(4), &segs);
        places.push((line, index));
    }
    let metrics = ScrollMetrics {
        total: count,
        view: rows,
        off: first,
    };
    scrollbar(buf, x + width - 1, y + 1, rows as u16, metrics, pal);
    places
}
