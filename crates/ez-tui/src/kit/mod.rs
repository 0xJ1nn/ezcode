//! Low-level cell drawing kit matching `brand/tui/src/kit.js` and `parts.js`.

mod diff;
pub mod frame;
pub mod lines;
pub mod text;
mod time;

pub use diff::{DiffLine, DiffRow, diff_rows};
pub use frame::{FrameCtx, FrameRow, FrameSpec, draw_frame};
pub use lines::{Block, FrameBlock, Line, RuleLine, Segs, plain};
pub use text::{clip, fmt_duration, fmt_percent, fmt_short, lr, pad, seg_len, shim, spin_glyph, tilde, wrap_segs};
pub use time::{age, time_of_day};

use ez_motion::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::theme::Palette;

/// Fills `area` with spaces using `style`.
pub fn fill(buf: &mut Buffer, area: Rect, style: Style) {
    let max_y = area.y.saturating_add(area.height).min(buf.area.bottom());
    let max_x = area.x.saturating_add(area.width).min(buf.area.right());
    for y in area.y..max_y {
        for x in area.x..max_x {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_char(' ').set_style(style);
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
    for ch in text.chars() {
        if cx >= limit {
            break;
        }
        if let Some(cell) = buf.cell_mut((cx, y)) {
            cell.set_char(ch).set_style(style);
        }
        cx += 1;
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

/// Writes segments over an optional surface, overriding canvas-backed run backgrounds.
pub fn put_segs_on<S: AsRef<str>>(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_width: u16,
    segs: &[(S, Style)],
    bg: Option<Color>,
    canvas: Color,
) -> u16 {
    let mapped: Vec<(&str, Style)> = segs
        .iter()
        .map(|(text, style)| {
            let style = match bg {
                Some(color) if style.bg.is_none() || style.bg == Some(canvas) => style.bg(color),
                _ => *style,
            };
            (text.as_ref(), style)
        })
        .collect();
    put_segs(buf, x, y, max_width, &mapped)
}

/// Right-aligns segments against `x_end` (exclusive).
pub fn put_right<S: AsRef<str>>(buf: &mut Buffer, x_end: u16, y: u16, segs: &[(S, Style)]) {
    let total: usize = segs.iter().map(|(t, _)| t.as_ref().chars().count()).sum();
    let start = x_end.saturating_sub(total as u16);
    put_segs(buf, start, y, x_end.saturating_sub(start), segs);
}

/// Centres segments horizontally inside `[x, x + width)`.
pub fn put_center<S: AsRef<str>>(buf: &mut Buffer, x: u16, width: u16, y: u16, segs: &[(S, Style)]) {
    let total: usize = segs.iter().map(|(t, _)| t.as_ref().chars().count()).sum();
    let pad = width.saturating_sub(total as u16) / 2;
    put_segs(buf, x.saturating_add(pad), y, width.saturating_sub(pad), segs);
}

/// Draws a rounded-corner box with optional left/right titles and returns its inner `Rect`.
pub fn rounded_box(
    buf: &mut Buffer,
    area: Rect,
    border: Style,
    bg: Style,
    title: &[(&str, Style)],
    rtitle: &[(&str, Style)],
) -> Rect {
    if area.width < 2 || area.height < 2 {
        return Rect::default();
    }
    fill(buf, area, bg);
    let x0 = area.x;
    let y0 = area.y;
    let x1 = area.x + area.width - 1;
    let y1 = area.y + area.height - 1;
    put_str(buf, x0, y0, 1, "╭", border);
    put_str(buf, x1, y0, 1, "╮", border);
    put_str(buf, x0, y1, 1, "╰", border);
    put_str(buf, x1, y1, 1, "╯", border);
    let horiz = "─".repeat(usize::from(area.width.saturating_sub(2)));
    put_str(buf, x0 + 1, y0, area.width - 2, &horiz, border);
    put_str(buf, x0 + 1, y1, area.width - 2, &horiz, border);
    for y in (y0 + 1)..y1 {
        put_str(buf, x0, y, 1, "│", border);
        put_str(buf, x1, y, 1, "│", border);
    }
    if !title.is_empty() && area.width > 6 {
        put_str(buf, x0 + 2, y0, 1, " ", border);
        let after = put_segs(buf, x0 + 3, y0, area.width - 6, title);
        put_str(buf, after, y0, 1, " ", border);
    }
    if !rtitle.is_empty() && area.width > 6 {
        let len = rtitle.iter().map(|(t, _)| t.chars().count()).sum::<usize>() as u16;
        let rx = x1.saturating_sub(len + 2);
        if rx > x0 + 3 {
            put_str(buf, rx - 1, y0, 1, " ", border);
            let after = put_segs(buf, rx, y0, len, rtitle);
            put_str(buf, after, y0, 1, " ", border);
        }
    }
    Rect::new(x0 + 1, y0 + 1, area.width - 2, area.height - 2)
}

/// Dims every existing cell in `buf` as a dialog backdrop.
pub fn dim_backdrop(buf: &mut Buffer, pal: Palette) {
    let style = pal.line();
    for cell in &mut buf.content {
        cell.set_style(style);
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
        ("━".repeat(width.saturating_sub(filled)), pal.rule()),
    ]
}

/// Draws a meter of `width` cells at `(x, y)` and returns the next x position.
pub fn put_meter(buf: &mut Buffer, x: u16, y: u16, ratio: f64, width: usize, pal: Palette) -> u16 {
    let segs = meter_segs(ratio, width, pal);
    put_segs(buf, x, y, width as u16, &segs)
}

/// Draws a keycap ` k ` in ink on card step three and returns the next x position.
pub fn keycap(buf: &mut Buffer, x: u16, y: u16, key: &str, pal: Palette) -> u16 {
    let text = format!(" {key} ");
    put_str(buf, x, y, text.chars().count() as u16, &text, pal.ink().bg(pal.s3))
}

/// Fills a selected list row with card step two and draws the bold accent caret.
pub fn select_row(buf: &mut Buffer, x: u16, y: u16, width: u16, pal: Palette) {
    fill(buf, Rect::new(x, y, width, 1), pal.text().bg(pal.s2));
    put_str(buf, x, y, 1, "›", pal.acc_bold().bg(pal.s2));
}

/// Draws a chip button: filled accent when `focused`, otherwise a keycap and a dim label.
pub fn button(buf: &mut Buffer, x: u16, y: u16, key: &str, label: &str, focused: bool, pal: Palette) -> u16 {
    if focused {
        let text = if key.is_empty() {
            format!(" {label} ")
        } else {
            format!(" {key} {label} ")
        };
        let style = pal.acc_rev().add_modifier(Modifier::BOLD);
        return put_str(buf, x, y, text.chars().count() as u16, &text, style);
    }
    let mut cx = put_str(buf, x, y, 1, " ", pal.ink());
    if key.is_empty() {
        cx = put_str(
            buf,
            cx,
            y,
            label.chars().count() as u16,
            label,
            pal.ink().add_modifier(Modifier::UNDERLINED),
        );
        return put_str(buf, cx, y, 1, " ", pal.ink());
    }
    cx = keycap(buf, cx, y, key, pal);
    cx = put_str(buf, cx, y, 1, " ", pal.ink());
    cx = put_str(buf, cx, y, label.chars().count() as u16, label, pal.dim());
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

/// Draws a top-right toast notification matching `P.toast`.
pub fn toast(
    buf: &mut Buffer,
    area: Rect,
    marker: &str,
    marker_style: Style,
    text: &str,
    sub: Option<&str>,
    pal: Palette,
) {
    let w = area.width.saturating_sub(4).min(46);
    if w < 10 || area.height < 5 {
        return;
    }
    let h = if sub.is_some() { 4 } else { 3 };
    let x = area.x + area.width - w - 1;
    let inner = rounded_box(buf, Rect::new(x, area.y + 1, w, h), pal.ink(), pal.ink(), &[], &[]);
    put_segs(
        buf,
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        &[(marker, marker_style), (text, pal.ink())],
    );
    if let Some(sub) = sub {
        put_str(
            buf,
            inner.x + 3,
            inner.y + 1,
            inner.width.saturating_sub(4),
            sub,
            pal.dim(),
        );
    }
}

/// Wraps plain text into lines at most `max_width` characters wide.
pub fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for word in para.split_whitespace() {
            let word_len = word.chars().count();
            let cur_len = current.chars().count();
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
