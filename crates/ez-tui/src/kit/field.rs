//! A field to type in: one lit row with the text and the caret.

use ez_protocol::Look;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{put_str, tint_rect, wash};
use crate::prompt::wrap::graphemes;
use crate::theme::{Hue, Palette};

/// Draws a field over a row. The hint stands in while nothing is written.
pub fn field(buf: &mut Buffer, row: Rect, text: &str, hint: &str, pal: Palette) {
    if row.width < 6 {
        return;
    }
    if pal.look == Look::Term16 {
        put_str(buf, row.x, row.y, 1, "▕", pal.line());
        put_str(buf, row.right() - 1, row.y, 1, "▏", pal.line());
    } else if pal.is_lit() {
        wash(buf, row, (Hue::Acc, 0.22), (Hue::Vio, 0.12), pal);
    } else {
        tint_rect(buf, row, pal.s3);
    }
    if text.is_empty() {
        put_str(buf, row.x + 3, row.y, row.width - 4, hint, pal.dim());
    }
    let end = put_end(buf, Rect::new(row.x + 2, row.y, row.width - 4, 1), text, pal);
    put_str(buf, end, row.y, 1, "▌", pal.acc());
}

/// Draws the field over a list or the one of a form: a bar at its left and a thin caret.
pub fn search_field(buf: &mut Buffer, row: Rect, text: &str, hint: &str, pal: Palette) {
    if row.width < 6 {
        return;
    }
    tint_rect(buf, row, pal.s2);
    put_str(buf, row.x, row.y, 1, "▌", pal.acc());
    if text.is_empty() {
        put_str(buf, row.x + 1, row.y, row.width - 2, hint, pal.line());
        return;
    }
    let end = put_end(buf, Rect::new(row.x + 1, row.y, row.width - 2, 1), text, pal);
    put_str(buf, end, row.y, 1, "▏", pal.ink());
}

/// Writes the end of a text that is too long, because that is where the caret is, and returns the cell after it.
fn put_end(buf: &mut Buffer, row: Rect, text: &str, pal: Palette) -> u16 {
    let glyphs = graphemes(text);
    let mut used = 0usize;
    let mut skip = glyphs.len();
    for (index, (_, width)) in glyphs.iter().enumerate().rev() {
        if used + width > usize::from(row.width) {
            break;
        }
        used += width;
        skip = index;
    }
    let shown: String = glyphs[skip..].iter().map(|(glyph, _)| *glyph).collect();
    put_str(buf, row.x, row.y, row.width, &shown, pal.ink())
}
