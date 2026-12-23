//! What the full pages are filled with. Each piece has one job; a page sets them side by side.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, Segs, columns, gauge, put_segs, put_str};
use crate::theme::{Hue, Palette, mix};

/// The style of a fact's name: quiet, leaning towards the hue of its pane.
fn fact_name(hue: Hue, pal: Palette) -> ratatui::style::Style {
    if pal.is_lit() {
        pal.fg(mix(pal.dim, pal.hue_color(hue), 0.55))
    } else {
        pal.dim()
    }
}

/// Facts under each other: the name of each, and its value beside it. Returns the next free row.
pub fn facts(buf: &mut Buffer, area: Rect, rows: &[(&str, Segs)], hue: Hue, pal: Palette) -> u16 {
    let names = rows.iter().map(|(name, _)| name.chars().count()).max().unwrap_or(0) as u16 + 2;
    let mut y = area.y;
    for (name, value) in rows {
        if y >= area.bottom() {
            break;
        }
        put_str(buf, area.x, y, names, name, fact_name(hue, pal));
        put_segs(buf, area.x + names, y, area.width.saturating_sub(names), value);
        y += 1;
    }
    y
}

/// A number that counts, what it is, and how it came about as columns.
#[derive(Debug, Clone, Copy)]
pub struct Tile<'a> {
    /// The name in the edge.
    pub title: &'a str,
    /// The number.
    pub value: &'a str,
    /// What it counts.
    pub unit: &'a str,
    /// The hue of the pane and of the feet of its columns.
    pub hue: Hue,
    /// The hue of their tops.
    pub top: Hue,
    /// The parts it came from, each 0 to 1.
    pub parts: &'a [f32],
}

impl Tile<'_> {
    /// Draws the tile.
    pub fn draw(&self, buf: &mut Buffer, area: Rect, pal: Palette) {
        let title = [(self.title, pal.ink_bold())];
        let pane = Pane {
            glow: Some(0.2),
            ..Pane::new(self.hue, &title)
        };
        let inner = pane.draw(buf, area, pal);
        let width = inner.width.saturating_sub(2);
        let words = [(self.value, pal.ink_bold()), ("  ", pal.text()), (self.unit, pal.dim())];
        put_segs(buf, inner.x + 1, inner.y, width, &words);
        if inner.height > 2 {
            let place = Rect::new(inner.x + 1, inner.y + 1, width, inner.height - 1);
            columns(buf, place, &spread(self.parts, place.width), &[self.hue, self.top], pal);
        }
    }
}

/// Widens each value to a column of its own, with a gap after it, so they fill `width`.
pub fn spread(values: &[f32], width: u16) -> Vec<f32> {
    const WIDEST: usize = 6;
    let width = usize::from(width);
    let shown = &values[values.len().saturating_sub(width / 2)..];
    let cells = (width / shown.len().max(1)).clamp(1, WIDEST);
    let mut out = vec![0.0; width - (cells * shown.len()).min(width)];
    // The newest is at the right edge; what is left over stays free at the left.
    out.reserve(width);
    for value in shown {
        out.extend((1..cells).map(|_| *value));
        out.push(0.0);
    }
    out.rotate_left(width - (cells * shown.len()).min(width));
    out
}

/// Draws a gauge at a place.
pub fn put_gauge(buf: &mut Buffer, at: (u16, u16), share: f64, cells: u16, hues: &[Hue], pal: Palette) {
    put_segs(buf, at.0, at.1, cells, &gauge(share, usize::from(cells), hues, pal));
}

#[cfg(test)]
mod tests {
    use super::spread;

    #[test]
    fn values_become_columns_with_gaps_and_the_newest_ones_win() {
        assert_eq!(spread(&[0.5, 1.0], 8), [0.5, 0.5, 0.5, 0.0, 1.0, 1.0, 1.0, 0.0]);
        assert_eq!(spread(&[], 4).len(), 4);
        let many: Vec<f32> = (0..100_u8).map(f32::from).collect();
        let shown = spread(&many, 10);
        assert_eq!((shown.len(), shown[8]), (10, 99.0));
    }
}
