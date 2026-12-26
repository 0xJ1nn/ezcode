//! Home's centred column: the object, where you are, the prompt and the session list.

use ez_motion::loaders::raised;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{clip, put_center, put_right, put_segs, put_str};
use crate::prompt;
use crate::prompt::wrap::cells;
use crate::screens::object::draw_object;
use crate::screens::session_rows::{Detail, draw_row};
use crate::store::{AppState, SavedSession, Screen};
use crate::styles::bar;
use crate::theme::Palette;

/// Draws Home's column under the header row of `area`; an empty session uses the same without the sessions. The
/// object takes every row the rest does not need.
pub fn draw_home_column(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette, show_sessions: bool) {
    let width = area.width;
    let mw = width.saturating_sub(4).min(96);
    let mx = area.x + (width - mw) / 2;
    // The bar takes one row in most styles; what it takes more is not there for the column.
    let height = area.height
        - bar::STYLES
            .look(&state.styles)
            .rows(width)
            .saturating_sub(1)
            .min(area.height);
    let most = match height {
        0..22 => 0,
        22..34 => 3,
        34.. => 5,
    };
    let sessions: Vec<SavedSession> = if show_sessions {
        state.sessions.iter().take(most).cloned().collect()
    } else {
        Vec::new()
    };
    state.home_rows = sessions.len();
    let prompt_h = prompt::height(state, mw, area.height);
    let under = prompt_h + 4 + sessions.len() as u16;
    let rows = raised::size(width.saturating_sub(4), height.saturating_sub(under + 4)).1;
    let mut y = area.y;
    if rows > 0 {
        y += 1 + (height.saturating_sub(2 + under + rows) / 2).max(1);
        draw_object(buf, Rect::new(area.x + 2, y, width - 4, rows), state, pal);
        y += rows + 1;
    } else {
        y += (height.saturating_sub(under) / 2).max(2);
    }
    draw_place(buf, Rect::new(area.x, y, width, 1), state, pal);
    y += 1;
    prompt::draw(buf, mx, y + prompt_h - 1, mw, state, pal, show_sessions);
    y += prompt_h + 1;
    let bottom = area.y + height.saturating_sub(1);
    if y >= bottom {
        state.home_rows = 0;
    } else if !sessions.is_empty() {
        draw_sessions(buf, Rect::new(mx, y, mw, bottom - y), &sessions, state, pal);
    } else if show_sessions && state.sessions_read {
        put_center(buf, area.x, width, y, &[("Type what you want to build.", pal.dim())]);
    }
}

/// The folder, the branch and the model on one row.
fn draw_place(buf: &mut Buffer, row: Rect, state: &mut AppState, pal: Palette) {
    let mut words = vec![(state.view.cwd.clone(), pal.dim())];
    for part in [state.view.branch.clone(), Some(state.model_name().to_owned())]
        .into_iter()
        .flatten()
    {
        words.push((" · ".to_owned(), pal.line()));
        words.push((part, pal.dim()));
    }
    let len: usize = words.iter().map(|(text, _)| cells(text)).sum();
    if len > usize::from(row.width) {
        let joined: String = words.iter().map(|(text, _)| text.as_str()).collect();
        words = vec![(clip(&joined, usize::from(row.width)), pal.dim())];
    }
    let len = (len as u16).min(row.width);
    let x = row.x + (row.width - len) / 2;
    put_segs(buf, x, row.y, len, &words);
    state.add_hit(Rect::new(x, row.y, len, 1), "header:folder");
}

/// The last sessions under their heading.
fn draw_sessions(buf: &mut Buffer, area: Rect, sessions: &[SavedSession], state: &mut AppState, pal: Palette) {
    put_str(buf, area.x + 2, area.y, 8, "sessions", pal.vio());
    let end = area.right().saturating_sub(2);
    let link = pal.dim().add_modifier(Modifier::UNDERLINED);
    put_right(buf, end, area.y, &[("all sessions", link)]);
    state.add_hit(Rect::new(end.saturating_sub(12), area.y, 12, 1), "header:folder");
    let shown = sessions.len().min(usize::from(area.height - 1));
    state.home_rows = shown;
    // Behind a dialog the picked row is the dialog's.
    if state.screen == Screen::Home {
        state.selected = state.selected.min(shown.saturating_sub(1));
    }
    let detail = if state.viewport_width < 100 {
        Detail::Home
    } else {
        Detail::HomeFolder
    };
    for (index, (saved, y)) in sessions.iter().take(shown).zip(area.y + 1..).enumerate() {
        let row = Rect::new(area.x + 2, y, area.width.saturating_sub(4), 1);
        draw_row(buf, row, state, saved, detail, index == state.selected, pal);
        state.add_hit(row, format!("home:session:{}", saved.id));
    }
}
