//! How a saved session reads in a list: what it is doing, its title, where it works and how old it is.

use ez_core::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{Beam, Travel, age, clip, put_right, put_str, select_row, tilde};
use crate::prompt::wrap::cells;
use crate::store::{AppState, SavedSession};
use crate::styles::tabs::mark;
use crate::theme::{Hue, Palette};

/// What a list has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Detail {
    /// The panel beside a session: age only, and no cell to spare.
    Panel,
    /// Home: age only.
    Home,
    /// Home in a wide window: folder and age.
    HomeFolder,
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
    let inset = match detail {
        Detail::Panel => 1,
        Detail::Home | Detail::HomeFolder => 2,
    };
    let x = row.x + inset;
    put_str(buf, x, row.y, 1, &sign.to_string(), pal.fg(pal.hue_color(hue)));

    let when = standing(state, saved, pal);
    let folder = clip(&tilde(&saved.folder), 30);
    let mut meta = match detail {
        Detail::Panel | Detail::Home => Vec::new(),
        Detail::HomeFolder => vec![(format!("{folder}  "), pal.line())],
    };
    meta.push((when.0, when.1));
    let used: usize = meta.iter().map(|(text, _)| cells(text)).sum();
    let room = usize::from(row.width).saturating_sub(used + 4 + usize::from(inset));
    let ink = if picked { pal.ink_bold() } else { pal.text() };
    let end = put_str(buf, x + 2, row.y, row.width, &clip(&saved.title, room), ink);
    let works = open.is_some_and(|view| view.is_busy() && !view.needs_you());
    if works && !picked && pal.is_lit() && detail == Detail::HomeFolder {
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

/// The same in two lines: the title over where it works and with what.
pub(super) fn draw_row_pair(
    buf: &mut Buffer,
    row: Rect,
    state: &AppState,
    saved: &SavedSession,
    picked: bool,
    pal: Palette,
) {
    let open = state.sessions_open().find(|view| view.id == saved.id);
    let (sign, hue) = open.map_or(('·', Hue::Line), |view| mark(state, view));
    let right = row.right().saturating_sub(1);
    if picked && !pal.is_lit() {
        put_str(buf, row.x, row.y, 1, "›", pal.acc_bold());
    }
    put_str(buf, row.x + 1, row.y, 1, &sign.to_string(), pal.fg(pal.hue_color(hue)));
    let when = standing(state, saved, pal);
    let room = usize::from(row.width).saturating_sub(cells(&when.0) + 6);
    let ink = if picked { pal.ink_bold() } else { pal.text() };
    put_str(buf, row.x + 3, row.y, row.width, &clip(&saved.title, room), ink);
    put_right(buf, right, row.y, &[when]);
    let turns = if saved.turns == 1 {
        "1 turn".to_owned()
    } else {
        format!("{} turns", saved.turns)
    };
    let room = usize::from(row.width).saturating_sub(cells(&turns) + 6);
    let about = clip(&format!("{}  {}", tilde(&saved.folder), saved.model), room);
    put_str(buf, row.x + 3, row.y + 1, row.width, &about, pal.dim());
    put_right(buf, right, row.y + 1, &[(turns, pal.dim())]);
}
