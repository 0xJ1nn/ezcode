//! A field to type in: one lit row with the text and the caret.

use ez_core::Look;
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
    // The end of a long text stays in sight, because that is where the caret is.
    let room = usize::from(row.width - 4);
    let glyphs = graphemes(text);
    let mut used = 0usize;
    let mut skip = glyphs.len();
    for (index, (_, width)) in glyphs.iter().enumerate().rev() {
        if used + width > room {
            break;
        }
        used += width;
        skip = index;
    }
    let shown: String = glyphs[skip..].iter().map(|(glyph, _)| *glyph).collect();
    let end = put_str(buf, row.x + 2, row.y, row.width - 4, &shown, pal.ink());
    put_str(buf, end, row.y, 1, "▌", pal.acc());
}
