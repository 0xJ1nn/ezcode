//! How a saved session reads in a list: what it is doing, its title, where it works and how old it is.

use ez_protocol::{Motion, SavedSession};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{Beam, Travel, age, clip, put_right, put_str, select_row, tilde};
use crate::prompt::wrap::cells;
use crate::store::AppState;
use crate::styles::tabs::mark;
use crate::theme::{Hue, Palette};

/// What a list has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Detail {
    /// Age only.
    Age,
    /// Folder and age.
    Folder,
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
    if picked {
        select_row(buf, row.x, row.y, row.width, pal);
    }
    let open = state.sessions_open().find(|view| view.id == saved.id);
    let (sign, hue) = open.map_or(('·', Hue::Line), |view| mark(state, view));
    put_str(buf, row.x + 1, row.y, 1, &sign.to_string(), pal.fg(pal.hue_color(hue)));

    let when = standing(state, saved, pal);
    let folder = clip(&tilde(&saved.folder), 30);
    let mut meta = match detail {
        Detail::Age => Vec::new(),
        Detail::Folder => vec![(format!("{folder}  "), pal.line())],
    };
    meta.push((when.0, when.1));
    let used: usize = meta.iter().map(|(text, _)| cells(text)).sum();
    let room = usize::from(row.width).saturating_sub(used + 5);
    let ink = if picked { pal.ink_bold() } else { pal.text() };
    let end = put_str(buf, row.x + 3, row.y, row.width, &clip(&saved.title, room), ink);
    let works = open.is_some_and(|view| view.is_busy() && !view.needs_you());
    if works && !picked && pal.is_lit() && detail != Detail::Age {
        // Work going on elsewhere, on a line that never touches the words beside it.
        let from = (end + 2).max(row.x + 29);
        let until = row.right().saturating_sub(used as u16 + 3);
        let cells = until.saturating_sub(from).min(18);
        let travel = if state.motion == Motion::Full {
            Travel::at(state.tick_ms, 50, usize::from(cells))
        } else {
            Travel::STILL
        };
        let beam = Beam {
            hues: &[Hue::Ok],
            k: 0.28,
            sign: '─',
            travel,
        };
        beam.draw_over(buf, from, row.y, cells, " ", pal);
    }
    put_right(buf, row.right().saturating_sub(1), row.y, &meta);
}

/// What a session is doing, or how long ago it was used.
pub(super) fn standing(state: &AppState, saved: &SavedSession, pal: Palette) -> (String, Style) {
    let open = state.sessions_open().find(|view| view.id == saved.id);
    match open {
        Some(view) if view.needs_you() => ("needs you".to_owned(), pal.acc_bold()),
        Some(view) if view.is_busy() => ("running".to_owned(), pal.ok()),
        Some(view) if view.done_unseen => ("done".to_owned(), pal.ok()),
        _ => (age(saved.active_at, state.now_unix, state.utc_offset), pal.dim()),
    }
}
