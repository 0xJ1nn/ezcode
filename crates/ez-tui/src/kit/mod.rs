//! Low-level cell drawing kit matching `brand/tui/src/kit.js` and `parts.js`.

mod diff;
mod field;
pub mod framed;
pub mod light;
pub mod lines;
pub mod pane;
pub mod text;
mod time;

pub use diff::{DiffLine, DiffRow, diff_rows};
pub use field::{field, search_field};
pub use framed::{FrameCtx, FrameRow, FrameSpec, draw_card, draw_frame};
pub use light::{Beam, Travel, Wash, columns, gauge, gauge_with, lit_row, squares, wash};
pub use lines::{Block, FrameBlock, Line, RuleLine, Segs, plain};
pub use pane::{Depth, Pane, frame};
pub use text::{clip, fmt_duration, fmt_percent, fmt_short, lr, pad, seg_len, shim, spin_glyph, tilde, wrap_segs};
pub use time::{age, time_of_day};

use ez_motion::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::prompt::wrap::{cells, graphemes};
use crate::theme::{Hue, Palette, mix, ramp};

/// Clears `area` and paints it with the surface of `style`.
pub fn fill(buf: &mut Buffer, area: Rect, style: Style) {
    let max_y = area.y.saturating_add(area.height).min(buf.area.bottom());
    let max_x = area.x.saturating_add(area.width).min(buf.area.right());
    for y in area.y..max_y {
        for x in area.x..max_x {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.reset();
                cell.set_style(style);
            }
        }
    }
}

/// Paints `color` as the background of `area` while keeping the glyphs already drawn there.
pub fn tint_rect(buf: &mut Buffer, area: Rect, color: Color) {
    let max_y = area.y.saturating_add(area.height).min(buf.area.bottom());
    let max_x = area.x.saturating_add(area.width).min(buf.area.right());
    for y in area.y..max_y {
        for x in area.x..max_x {
            if let Some(cell) = buf.cell_mut((x, y)) {
                let mut style = cell.style();
                style.bg = Some(color);
                cell.set_style(style);
            }
        }
    }
}

/// Writes `text` starting at `(x, y)`, clipping cleanly at `max_width` cells.
pub fn put_str(buf: &mut Buffer, x: u16, y: u16, max_width: u16, text: &str, style: Style) -> u16 {
    if y >= buf.area.bottom() || x >= buf.area.right() || max_width == 0 {
        return x;
    }
    let limit = x.saturating_add(max_width).min(buf.area.right());
    let mut cx = x;
    for (glyph, width) in graphemes(text) {
        if width == 0 {
            continue;
        }
        let width = width as u16;
        if cx.saturating_add(width) > limit {
            break;
        }
        if cx > 0
            && let Some(prev) = buf.cell_mut((cx - 1, y))
            && cells(prev.symbol()) > 1
        {
            // Writing into the second half of an older wide glyph clears that glyph.
            prev.set_symbol(" ");
        }
        for step in 0..width {
            if let Some(cell) = buf.cell_mut((cx + step, y)) {
                // The glyph is new; the surface under it stays unless the style brings its own.
                cell.modifier = Modifier::empty();
                // A wide glyph covers the cells after it; clear them so old text never shows through.
                cell.set_symbol(if step == 0 { glyph } else { " " }).set_style(style);
            }
        }
        cx = cx.saturating_add(width);
    }
    cx
}

/// Writes segments `(text, style)` left to right, clipped at `max_width`.
pub fn put_segs<S: AsRef<str>>(buf: &mut Buffer, x: u16, y: u16, max_width: u16, segs: &[(S, Style)]) -> u16 {
    let mut cx = x;
    let end = x.saturating_add(max_width);
    for (text, style) in segs {
        if cx >= end {
            break;
        }
        cx = put_str(buf, cx, y, end - cx, text.as_ref(), *style);
    }
    cx
}

/// Right-aligns segments against `x_end` (exclusive).
pub fn put_right<S: AsRef<str>>(buf: &mut Buffer, x_end: u16, y: u16, segs: &[(S, Style)]) {
    let total: usize = segs.iter().map(|(t, _)| cells(t.as_ref())).sum();
    let start = x_end.saturating_sub(total as u16);
    put_segs(buf, start, y, x_end.saturating_sub(start), segs);
}

/// Centres segments horizontally inside `[x, x + width)`.
pub fn put_center<S: AsRef<str>>(buf: &mut Buffer, x: u16, width: u16, y: u16, segs: &[(S, Style)]) {
    let total: usize = segs.iter().map(|(t, _)| cells(t.as_ref())).sum();
    let pad = width.saturating_sub(total as u16) / 2;
    put_segs(buf, x.saturating_add(pad), y, width.saturating_sub(pad), segs);
}

/// Dims every existing cell in `buf` as a dialog backdrop, `there` of the way. Lit surfaces stay, a step quieter.
pub fn dim_backdrop(buf: &mut Buffer, there: f32, pal: Palette) {
    let style = pal.line();
    let line = style.fg.unwrap_or(pal.line);
    for cell in &mut buf.content {
        let (fg, bg) = (cell.fg, cell.bg);
        cell.modifier = Modifier::empty();
        cell.set_style(style);
        cell.bg = pal.bg;
        if pal.is_lit() {
            cell.fg = mix(fg, line, there);
            cell.bg = mix(bg, pal.bg, 0.6 * there);
        }
    }
}

/// Draws what is in `area` as far as it is `there`, 0 to 1, in a look with light.
pub fn fade(buf: &mut Buffer, area: Rect, there: f32, pal: Palette) {
    if there >= 1.0 || !pal.is_lit() {
        return;
    }
    let area = area.intersection(buf.area);
    for (x, y) in (area.top()..area.bottom()).flat_map(|y| (area.left()..area.right()).map(move |x| (x, y))) {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.fg = mix(pal.bg, cell.fg, there);
            cell.bg = mix(pal.bg, cell.bg, there);
        }
    }
}

/// Lets the last `letters` of a row fade out, in a look with light.
pub fn soften_end(buf: &mut Buffer, row: Rect, letters: usize, pal: Palette) {
    let written = |x: &u16| buf.cell((*x, row.y)).is_some_and(|cell| cell.symbol() != " ");
    let Some(end) = (row.left()..row.right()).rev().find(written).filter(|_| pal.is_lit()) else {
        return;
    };
    for (step, x) in (row.left()..=end).rev().take(letters).enumerate() {
        if let Some(cell) = buf.cell_mut((x, row.y)) {
            cell.fg = mix(cell.bg, cell.fg, (step + 1) as f32 / (letters + 1) as f32);
        }
    }
}

/// Scroll viewport metrics passed to [`scrollbar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollMetrics {
    /// Total scrollable items or lines.
    pub total: usize,
    /// Visible rows inside the viewport.
    pub view: usize,
    /// First visible row offset from top.
    pub off: usize,
}

/// Draws a heavy line scrollbar thumb along a box's right border.
pub fn scrollbar(buf: &mut Buffer, x: u16, y: u16, height: u16, metrics: ScrollMetrics, pal: Palette) {
    let ScrollMetrics { total, view, off } = metrics;
    if total <= view || height < 3 {
        return;
    }
    let thumb = ((usize::from(height) * view) / total).max(1).min(usize::from(height));
    let max_off = total.saturating_sub(view).max(1);
    let top = ((usize::from(height) - thumb) * off.min(max_off)) / max_off;
    for row in 0..thumb {
        put_str(buf, x, y + (top + row) as u16, 1, "┃", pal.line());
    }
}

/// Returns the coloured meter runs for `ratio` at `width` cells, matching `P.bar`.
pub fn meter_segs(ratio: f64, width: usize, pal: Palette) -> Vec<(String, Style)> {
    let clamped = ratio.clamp(0.0, 1.0);
    let rounded = (clamped * width as f64).round() as usize;
    let filled = if clamped > 0.0 { rounded.max(1).min(width) } else { 0 };
    let style = if clamped > 0.9 {
        pal.err()
    } else if clamped > 0.7 {
        pal.warn()
    } else {
        pal.ok()
    };
    vec![
        ("━".repeat(filled), style),
        ("·".repeat(width.saturating_sub(filled)), pal.rule()),
    ]
}

/// Draws a meter of `width` cells at `(x, y)` and returns the next x position.
pub fn put_meter(buf: &mut Buffer, x: u16, y: u16, ratio: f64, width: usize, pal: Palette) -> u16 {
    let segs = meter_segs(ratio, width, pal);
    put_segs(buf, x, y, width as u16, &segs)
}

/// Draws a keycap ` k ` in ink on its own surface and returns the next x position.
pub fn keycap(buf: &mut Buffer, x: u16, y: u16, key: &str, pal: Palette) -> u16 {
    let text = format!(" {key} ");
    put_str(buf, x, y, cells(&text) as u16, &text, cap_style(pal))
}

/// The letters of a keycap: bold where the cap is lit.
pub fn cap_style(pal: Palette) -> Style {
    let ink = if pal.is_lit() { pal.ink_bold() } else { pal.ink() };
    ink.bg(pal.cap())
}

/// Lights a selected list row and draws the bold accent caret.
pub fn select_row(buf: &mut Buffer, x: u16, y: u16, width: u16, pal: Palette) {
    let row = Rect::new(x, y, width, 1);
    fill(buf, row, pal.canvas());
    lit_row(buf, row, pal);
    put_str(buf, x, y, 1, "›", pal.acc_bold());
}

/// The one button to press: filled, running from the accent to violet.
pub fn primary(text: &str, pal: Palette) -> Segs {
    let filled = pal.acc_rev().add_modifier(Modifier::BOLD);
    if !pal.is_lit() {
        return vec![(text.to_owned(), filled)];
    }
    let count = text.chars().count().max(1) as f32;
    let letters = text.chars().zip(0_u16..);
    let color = |index: u16| {
        ramp(
            &[pal.hue_color(Hue::Acc), pal.hue_color(Hue::Vio)],
            f32::from(index) / count * 0.9,
        )
    };
    letters
        .map(|(letter, index)| (letter.to_string(), filled.bg(color(index))))
        .collect()
}

/// Draws a chip button: filled when `focused`, otherwise a keycap and a dim label.
pub fn button(buf: &mut Buffer, x: u16, y: u16, key: &str, label: &str, focused: bool, pal: Palette) -> u16 {
    if focused {
        let text = if key.is_empty() {
            format!(" {label} ")
        } else {
            format!(" {key} {label} ")
        };
        return put_segs(buf, x, y, cells(&text) as u16, &primary(&text, pal));
    }
    let mut cx = put_str(buf, x, y, 1, " ", pal.ink());
    if key.is_empty() {
        cx = put_str(
            buf,
            cx,
            y,
            cells(label) as u16,
            label,
            pal.ink().add_modifier(Modifier::UNDERLINED),
        );
        return put_str(buf, cx, y, 1, " ", pal.ink());
    }
    cx = keycap(buf, cx, y, key, pal);
    cx = put_str(buf, cx, y, 1, " ", pal.ink());
    cx = put_str(buf, cx, y, cells(label) as u16, label, pal.dim());
    put_str(buf, cx, y, 1, " ", pal.ink())
}

/// Renders an `ez-motion` `Frame` into `buf` at `(x, y)`.
pub fn render_motion_frame(buf: &mut Buffer, x: u16, y: u16, frame: &Frame, pal: Palette) {
    for (row_idx, row) in frame.rows.iter().enumerate() {
        let cy = y.saturating_add(row_idx as u16);
        if cy >= buf.area.bottom() {
            break;
        }
        for (col_idx, cell) in row.iter().enumerate() {
            if cell.ch == ' ' {
                continue;
            }
            let cx = x.saturating_add(col_idx as u16);
            if cx >= buf.area.right() {
                break;
            }
            if let Some(dst) = buf.cell_mut((cx, cy)) {
                dst.set_char(cell.ch).set_style(pal.for_tone(cell.tone));
            }
        }
    }
}

/// Draws a top-right toast notification matching `P.toast`, and returns where it is.
pub fn toast(
    buf: &mut Buffer,
    area: Rect,
    marker: &str,
    marker_style: Style,
    text: &str,
    sub: Option<&str>,
    pal: Palette,
) -> Rect {
    let w = area.width.saturating_sub(4).min(46);
    if w < 10 || area.height < 5 {
        return Rect::ZERO;
    }
    // A reason is worth its lines: cut off, it would not say what to do.
    let mut lines = sub.map_or_else(Vec::new, |sub| wrap_text(sub, usize::from(w - 6)));
    lines.truncate(usize::from(area.height - 4).min(5));
    let h = 3 + lines.len() as u16;
    let x = area.x + area.width - w - 1;
    let pane = Pane::new(Hue::Vio, &[]).depth(Depth::Raised);
    let bounds = Rect::new(x, area.y + 1, w, h);
    // Clear the whole box first, so text under the toast can never splice through its edge.
    fill(buf, bounds, pal.canvas());
    let inner = pane.draw(buf, bounds, pal);
    put_segs(
        buf,
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        &[(marker, marker_style), (text, pal.ink())],
    );
    for (line, y) in lines.iter().zip(inner.y + 1..) {
        put_str(buf, inner.x + 3, y, inner.width.saturating_sub(4), line, pal.dim());
    }
    bounds
}

/// Wraps plain text into lines at most `max_width` cells wide.
pub fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for word in para.split_whitespace() {
            let word_len = cells(word);
            let cur_len = cells(&current);
            if current.is_empty() {
                current.push_str(word);
            } else if cur_len + 1 + word_len <= max_width {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(current);
                current = word.to_owned();
            }
        }
        lines.push(current);
    }
    lines
}
