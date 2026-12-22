//! How a saved session reads in a list: what it is doing, its title, where it works and how old it is.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{age, clip, fill, put_right, put_str, tilde};
use crate::store::{AppState, SavedSession};
use crate::styles::tabs::mark;
use crate::theme::Palette;

/// What a list has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Detail {
    /// Age only.
    Age,
    /// Folder and age.
    Folder,
    /// Folder, how many turns, and age.
    Turns,
}

/// Draws one session in one row.
pub(super) fn draw_row(
    buf: &mut Buffer,
    row: Rect,
    state: &AppState,
    saved: &SavedSession,
    detail: Detail,
    picked: bool,
    pal: Palette,
) {
    let on = |style: Style| if picked { style.bg(pal.s2) } else { style };
    if picked {
        fill(buf, row, pal.text().bg(pal.s2));
        put_str(buf, row.x, row.y, 1, "›", on(pal.acc_bold()));
    }
    let open = state.sessions_open().find(|view| view.id == saved.id);
    let (sign, hue) = open.map_or(('·', crate::theme::Hue::Line), |view| mark(state, view));
    put_str(
        buf,
        row.x + 1,
        row.y,
        1,
        &sign.to_string(),
        on(pal.fg(pal.hue_color(hue))),
    );

    let when = match open {
        Some(view) if view.needs_you() => ("needs you".to_owned(), pal.acc()),
        Some(view) if view.is_busy() => ("running".to_owned(), pal.text()),
        Some(view) if view.done_unseen => ("done".to_owned(), pal.ok()),
        _ => (age(saved.active_at, state.now_unix, state.utc_offset), pal.dim()),
    };
    let folder = clip(&tilde(&saved.folder), 30);
    let turns = if saved.turns == 1 {
        "1 turn".to_owned()
    } else {
        format!("{} turns", saved.turns)
    };
    let mut meta = match detail {
        Detail::Age => Vec::new(),
        Detail::Folder => vec![(format!("{folder}  "), on(pal.line()))],
        Detail::Turns => vec![
            (format!("{folder}  "), on(pal.line())),
            (format!("{turns}  "), on(pal.dim())),
        ],
    };
    meta.push((when.0, on(when.1)));
    let used: usize = meta.iter().map(|(text, _)| text.chars().count()).sum();
    let room = usize::from(row.width).saturating_sub(used + 5);
    let ink = if picked { pal.ink_bold() } else { pal.text() };
    put_str(buf, row.x + 3, row.y, row.width, &clip(&saved.title, room), on(ink));
    put_right(buf, row.right().saturating_sub(1), row.y, &meta);
}
