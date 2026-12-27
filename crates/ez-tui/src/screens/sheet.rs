//! The dialog every page is drawn in: a frame over what is behind it, a search field, one list and its keys.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{
    Depth, Pane, ScrollMetrics, Segs, clip, dim_backdrop, fill, gauge, put_right, put_segs, put_str, scrollbar,
    search_field, select_row, wash,
};
use crate::prompt::wrap::cells;
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::store::glide::{Glide, Way};
use crate::theme::{Hue, Palette};

/// Windows lower than this have no rows to spare around the dialog and inside it.
const TIGHT: u16 = 20;
/// Rows a dialog rises while it opens.
const RISE: f32 = 2.0;
/// Cells before the gauge of a meter.
const METER_LEFT: u16 = 40;
/// Cells after it.
const METER_RIGHT: u16 = 16;

/// What a dialog is called, how wide it may be, and which keys it takes.
pub(super) struct Sheet<'a> {
    pub title: &'a str,
    pub hue: Hue,
    pub width: u16,
    /// The hint of its search field, when it has one.
    pub ask: Option<&'a str>,
    /// Words at the right of the search field, or of the keys without one.
    pub note: &'a str,
    /// Its keys: the key, what it does, and what a click on it is called.
    pub keys: &'a [(&'a str, &'a str, &'a str)],
}

/// One line of the list.
pub(super) enum Item {
    Gap,
    /// The name of a part, and what its columns are.
    Head(Segs, Segs),
    /// Something to read.
    Text(Segs, Segs),
    /// Something that belongs to the row above it, and stays in sight with it.
    Under(Segs),
    /// The same as a field that is typed in.
    Field(Segs),
    /// Something to pick, and what a click on it is called.
    Row(Segs, Segs, String),
    /// A share of something as a gauge between two texts.
    Meter(Segs, f64, [Hue; 2], Segs),
}

/// How a line takes part in scrolling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Head,
    Row,
    Under,
    Other,
}

impl Item {
    const fn kind(&self) -> Kind {
        match self {
            Self::Head(..) => Kind::Head,
            Self::Row(..) => Kind::Row,
            Self::Under(_) | Self::Field(_) => Kind::Under,
            Self::Gap | Self::Text(..) | Self::Meter(..) => Kind::Other,
        }
    }
}

impl Sheet<'_> {
    /// Draws the dialog with room for `lines` over what is behind it, and returns the room of its list. It
    /// grows with what it has to show and does not shrink while it is open.
    pub fn open(&self, buf: &mut Buffer, area: Rect, lines: usize, state: &mut AppState, pal: Palette) -> Rect {
        draw_behind(buf, area, state, pal);
        let there = state.glides.to(Glide::Dialog, Way::IN);
        dim_backdrop(buf, there, pal);
        let tight = area.height < TIGHT;
        let gap = u16::from(!tight);
        let above = 1 + gap + if self.ask.is_some() { 1 + gap } else { 0 };
        let below = gap + 2;
        let room = area.height - if tight { 0 } else { 2 };
        let wanted = u16::try_from(lines).unwrap_or(u16::MAX).max(3);
        let height = wanted.saturating_add(above + below).max(state.sheet_rows).min(room);
        state.sheet_rows = height;
        let width = self.width.min(area.width - if area.width < 30 { 0 } else { 2 });
        let mut place = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) * 2 / 5,
            width,
            height,
        );
        // It comes up the last rows of its way.
        let rise = ((1.0 - there) * RISE).round() as u16;
        place.y = (place.y + rise).min(area.bottom() - height);
        state.dialog = Some((place, there));
        if place.x < area.x + 2 {
            // What is behind would stand right against the edges of the dialog.
            fill(
                buf,
                Rect {
                    x: area.x,
                    width: area.width,
                    ..place
                },
                pal.canvas(),
            );
        }
        Pane::new(self.hue, &[(self.title, pal.ink_bold())])
            .right(&[("esc", pal.ink_bold()), (" close", pal.dim())])
            .depth(Depth::Raised)
            .draw(buf, place, pal);
        state.add_hit(Rect::new(place.right().saturating_sub(13), place.y, 11, 1), "key:back");
        let list = Rect::new(
            place.x + 3,
            place.y + above,
            width.saturating_sub(6),
            height.saturating_sub(above + below),
        );
        if let Some(hint) = self.ask {
            let note = if usize::from(list.width) > cells(self.note) + 30 {
                self.note
            } else {
                ""
            };
            let field = list.width.saturating_sub(cells(note) as u16 + 2);
            let row = Rect::new(list.x, place.y + 1 + gap, field, 1);
            search_field(buf, row, &state.query, hint, pal);
            put_right(buf, list.right(), row.y, &[(note, pal.dim())]);
        }
        let foot = Rect::new(list.x, place.bottom() - 2, list.width, 1);
        self.draw_keys(buf, foot, state, pal);
        list
    }

    fn draw_keys(&self, buf: &mut Buffer, row: Rect, state: &mut AppState, pal: Palette) {
        let note = if self.ask.is_none() { self.note } else { "" };
        let mut x = row.x;
        for (key, word, hit) in self.keys {
            let width = (cells(key) + 1 + cells(word)) as u16;
            if x + width > row.right() {
                break;
            }
            put_segs(
                buf,
                x,
                row.y,
                width,
                &[(*key, pal.ink_bold()), (" ", pal.dim()), (*word, pal.dim())],
            );
            if !hit.is_empty() {
                state.add_hit(Rect::new(x, row.y, width, 1), *hit);
            }
            x += width + 3;
        }
        if usize::from(row.right().saturating_sub(x)) > cells(note) {
            put_right(buf, row.right(), row.y, &[(note, pal.dim())]);
        }
    }
}

/// Draws the lines with the picked row in sight, or from where the page was scrolled to when it has no rows.
pub(super) fn draw_items(buf: &mut Buffer, list: Rect, items: &[Item], state: &mut AppState, pal: Palette) {
    let kinds: Vec<Kind> = items.iter().map(Item::kind).collect();
    let picked = settle(&kinds, usize::from(list.height), state);
    let first = list_top(state.page_scroll, list, state);
    for ((index, item), y) in items.iter().enumerate().skip(first).zip(list.y..list.bottom()) {
        put_item(
            buf,
            Rect { y, height: 1, ..list },
            item,
            picked == Some(index),
            state,
            pal,
        );
    }
    draw_bar(buf, list, items.len(), first, pal);
}

/// The first line of a list in this frame, on its way to `top`.
pub(super) fn list_top(top: usize, list: Rect, state: &mut AppState) -> usize {
    let way = Way::line(top, usize::from(list.height));
    state.glides.to(Glide::List, way).round() as usize
}

/// Moves the list so the picked row is in sight, and returns the line it is on.
pub(super) fn settle(kinds: &[Kind], view: usize, state: &mut AppState) -> Option<usize> {
    let count = kinds.iter().filter(|kind| **kind == Kind::Row).count();
    if count == 0 {
        state.page_scroll = state.page_scroll.min(kinds.len().saturating_sub(view));
        return None;
    }
    state.selected = state.selected.min(count - 1);
    let mut rows = kinds.iter().enumerate().filter(|(_, kind)| **kind == Kind::Row);
    let at = rows.nth(state.selected).map_or(0, |(at, _)| at);
    state.page_scroll = first_shown(kinds, at, view, state.page_scroll);
    Some(at)
}

/// The first line to show: `top` as long as the picked row, what belongs to it and the heading right above it
/// are in sight from there.
fn first_shown(kinds: &[Kind], at: usize, view: usize, top: usize) -> usize {
    let under = kinds[at + 1..].iter().take_while(|kind| **kind == Kind::Under).count();
    let is_headed = view > 1 && at > 0 && kinds[at - 1] == Kind::Head;
    let most = at - usize::from(is_headed);
    let least = (at + under + 1).saturating_sub(view).min(most);
    top.min(kinds.len().saturating_sub(view)).clamp(least, most)
}

/// The scrollbar in the frame of the dialog, for a list that is longer than its room.
pub(super) fn draw_bar(buf: &mut Buffer, list: Rect, total: usize, first: usize, pal: Palette) {
    let metrics = ScrollMetrics {
        total,
        view: usize::from(list.height),
        off: first,
    };
    scrollbar(buf, list.right() + 2, list.y, list.height, metrics, pal);
}

/// Draws one line.
pub(super) fn put_item(buf: &mut Buffer, row: Rect, item: &Item, picked: bool, state: &mut AppState, pal: Palette) {
    let whole = Rect::new(row.x.saturating_sub(2), row.y, row.width + 4, 1);
    match item {
        Item::Gap => {}
        Item::Head(left, right) | Item::Text(left, right) => put_pair(buf, row, left, right),
        Item::Under(segs) => put_clipped(buf, row, segs),
        Item::Field(segs) => {
            wash(buf, whole, (Hue::Acc, 0.2), (Hue::Vio, 0.1), pal);
            put_clipped(buf, row, segs);
        }
        Item::Row(left, right, hit) => {
            if picked {
                select_row(buf, whole.x, row.y, whole.width, pal);
            }
            put_pair(buf, row, left, right);
            state.add_hit(whole, hit.clone());
        }
        Item::Meter(left, share, hues, right) => {
            let (before, after) = if row.width < 60 {
                (row.width / 2, 0)
            } else {
                (METER_LEFT, METER_RIGHT)
            };
            put_clipped(
                buf,
                Rect {
                    width: before.saturating_sub(1),
                    ..row
                },
                left,
            );
            put_right(buf, row.right(), row.y, right);
            if after > 0 {
                let cells = row.width - before - after;
                put_segs(
                    buf,
                    row.x + before,
                    row.y,
                    cells,
                    &gauge(*share, usize::from(cells), hues, pal),
                );
            }
        }
    }
}

/// Writes the left part with an ellipsis where the right one leaves no room for the rest of it.
fn put_pair(buf: &mut Buffer, row: Rect, left: &Segs, right: &Segs) {
    let taken: usize = right.iter().map(|(text, _)| cells(text)).sum();
    let taken = if taken == 0 { 0 } else { taken as u16 + 2 };
    if taken + 12 > row.width {
        put_clipped(buf, row, left);
        return;
    }
    put_clipped(
        buf,
        Rect {
            width: row.width - taken,
            ..row
        },
        left,
    );
    put_right(buf, row.right(), row.y, right);
}

fn put_clipped(buf: &mut Buffer, row: Rect, segs: &Segs) {
    let mut x = row.x;
    for (text, style) in segs {
        let room = row.right().saturating_sub(x);
        x = put_str(buf, x, row.y, room, &clip(text, usize::from(room)), *style);
    }
}

#[cfg(test)]
mod tests {
    use super::Kind::{Head, Other, Row, Under};
    use super::first_shown;

    #[test]
    fn the_list_moves_only_as_far_as_the_picked_row_needs() {
        let kinds = [Head, Row, Row, Other, Head, Row];
        assert_eq!(first_shown(&kinds, 1, 3, 0), 0);
        assert_eq!(first_shown(&kinds, 2, 3, 0), 0);
        assert_eq!(first_shown(&kinds, 5, 3, 0), 3);
        assert_eq!(
            first_shown(&kinds, 2, 3, 3),
            2,
            "up again, and no further than it needs"
        );
        assert_eq!(first_shown(&kinds, 1, 3, 2), 0, "with the heading above it");
        assert_eq!(first_shown(&kinds, 5, 3, 40), 3, "a list that became shorter");
        assert_eq!(first_shown(&kinds, 5, 9, 0), 0);
    }

    #[test]
    fn what_belongs_to_the_picked_row_stays_in_sight_with_it() {
        let kinds = [Row, Row, Row, Under, Under, Row];
        assert_eq!(first_shown(&kinds, 2, 3, 0), 2);
        assert_eq!(
            first_shown(&kinds, 2, 2, 0),
            2,
            "the row itself wins when not all of it fits"
        );
    }
}
