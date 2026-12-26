//! The model picker: providers first, then the models of one.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{Depth, Pane, dim_backdrop, fill, put_right, put_str};
use crate::screens::pick_list::{draw_lines, draw_search, draw_table_head, model_count};
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::store::picks::{Line, PickRow, rows};
use crate::theme::{Hue, Palette};

/// Draws the picker over the session or Home.
pub fn draw_models(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    dim_backdrop(buf, pal);
    // A small window has no room to show what is behind.
    let around = if area.width < 30 || area.height < 16 { 0 } else { 4 };
    let (width, height) = ((area.width - around).min(84), (area.height - around).min(24));
    let place = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    if place.x < area.x + 4 {
        // What is behind would stand right against the edges of the dialog.
        fill(buf, Rect::new(area.x, place.y, area.width, height), pal.canvas());
    }
    draw_pane(buf, place, state, pal);
    let foot = place.bottom().saturating_sub(2);
    let list = Rect::new(
        place.x + 4,
        place.y + 2,
        width.saturating_sub(7),
        foot.saturating_sub(place.y + 3),
    );
    if list.height < 3 || list.width < 12 {
        return;
    }
    let lines = state.pick_lines();
    let search = Rect { height: 1, ..list };
    draw_search(buf, search, &note(&lines, state), state, pal);
    let mut top = 2;
    if state.pick.provider.is_some() && rows(&lines).any(|row| matches!(row, PickRow::Model(_))) {
        draw_table_head(buf, Rect::new(list.x, list.y + top, list.width, 1), pal);
        top += 1;
    }
    let shown = Rect::new(list.x, list.y + top, list.width, list.height.saturating_sub(top));
    draw_lines(buf, shown, &lines, "models:row", state, pal);
    draw_foot(
        buf,
        Rect::new(place.x + 3, foot, width.saturating_sub(6), 1),
        state,
        pal,
    );
}

/// The frame, with where this is at its top and how old the list is at its foot.
fn draw_pane(buf: &mut Buffer, place: Rect, state: &AppState, pal: Palette) {
    let right = [("esc", pal.ink_bold()), (" close", pal.dim())];
    let here = pal.cyan().add_modifier(Modifier::BOLD);
    let provider = state.pick.provider.as_deref().map(|name| state.provider_title(name));
    let mut title: Vec<(&str, Style)> = vec![("model", if provider.is_some() { pal.dim() } else { here })];
    if let Some(provider) = &provider {
        title.extend([("› ", pal.line()), (provider.as_str(), here)]);
    }
    Pane::new(Hue::Cyan, &title)
        .right(&right)
        .depth(Depth::Raised)
        .draw(buf, place, pal);
    let checked = state.catalog.checked_at.filter(|_| state.now_unix > 0);
    if let Some(at) = checked {
        let words = format!(" updated {} ", ago(state.now_unix.saturating_sub(at)));
        put_right(buf, place.right() - 2, place.bottom() - 1, &[(words, pal.dim())]);
    }
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => "just now".to_owned(),
        60..3_600 => format!("{} min ago", seconds / 60),
        3_600..86_400 => format!("{} h ago", seconds / 3_600),
        _ => format!("{} d ago", seconds / 86_400),
    }
}

/// How much there is, at the right of the search field.
fn note(lines: &[Line], state: &AppState) -> String {
    if !state.query.trim().is_empty() {
        let found = rows(lines).filter(|row| matches!(row, PickRow::Model(_))).count();
        return format!("{found} found");
    }
    match &state.pick.provider {
        Some(provider) => model_count(provider, state),
        None => format!("{} connected", state.connected().len()),
    }
}

fn draw_foot(buf: &mut Buffer, row: Rect, state: &mut AppState, pal: Palette) {
    let searching = !state.query.is_empty();
    let enter = if searching || state.pick.provider.is_some() {
        "use"
    } else {
        "open"
    };
    let (key, word, hit) = match (searching, state.pick.provider.is_some()) {
        (true, _) => ("esc", "clear", "key:back"),
        (false, true) => ("esc", "providers", "key:back"),
        (false, false) => ("type", "search", ""),
    };
    let mut x = row.x;
    for (key, word, hit) in [("⏎", enter, "models:use"), (key, word, hit)] {
        let start = x;
        x = put_str(buf, x, row.y, row.right().saturating_sub(x), key, pal.ink_bold());
        x = put_str(buf, x + 1, row.y, row.right().saturating_sub(x + 1), word, pal.dim());
        if !hit.is_empty() {
            state.add_hit(Rect::new(start, row.y, x - start, 1), hit);
        }
        x += 3;
    }
}
