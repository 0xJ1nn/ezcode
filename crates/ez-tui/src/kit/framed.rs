//! Framed pane drawing matching `T.frame` and `T.draw` in the design.

use ez_protocol::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::kit::light::Wash;
use crate::kit::{put_right, put_segs, put_str, seg_len};
use crate::prompt::wrap::graphemes;
use crate::theme::Palette;

/// Drawing context for framed panes.
pub struct FrameCtx<'a> {
    /// Target buffer.
    pub buf: &'a mut Buffer,
    /// Active palette.
    pub pal: Palette,
    /// Elapsed animation clock in milliseconds.
    pub tick_ms: u64,
    /// Motion intensity; only `Full` sweeps the bottom rule.
    pub motion: Motion,
    /// Visible viewport rectangle.
    pub clip: Rect,
}

/// One content row of a framed pane.
#[derive(Debug, Clone)]
pub struct FrameRow {
    /// Styled runs drawn from the inner padding.
    pub segs: Vec<(String, Style)>,
    /// Optional surface across the full inner width.
    pub bg: Option<Wash>,
}

/// A framed pane drawn like `T.frame` and `T.draw`.
pub struct FrameSpec<'a> {
    /// Hairline colour.
    pub edge: Color,
    /// Interior tint when a row carries no surface of its own.
    pub fill: Option<Wash>,
    /// Top-edge title runs.
    pub title: &'a [(String, Style)],
    /// Top-edge right title runs.
    pub right: &'a [(String, Style)],
    /// Content rows between the top and bottom edges.
    pub rows: &'a [FrameRow],
    /// Hue sweeping the bottom rule while running.
    pub sweep: Option<Color>,
}

/// Draws a borderless shaded card (tinted header band + shaded rows, no side walls) clipped to `ctx.clip`.
pub fn draw_card(ctx: &mut FrameCtx, x: u16, y: i32, width: u16, spec: &FrameSpec) {
    if width < 4 {
        return;
    }
    let pal = ctx.pal;
    let flat = pal.look == ez_protocol::Look::Term16;
    let height = spec.rows.len() + 1;
    for row_idx in 0..height {
        let row_y = y + row_idx as i32;
        if row_y < i32::from(ctx.clip.top()) || row_y >= i32::from(ctx.clip.bottom()) {
            continue;
        }
        let cy = row_y as u16;
        let rect = Rect::new(x, cy, width, 1);
        if row_idx == 0 {
            if !flat {
                Wash::from(pal.s2).paint(ctx.buf, rect);
            }
            let inner = usize::from(width).saturating_sub(4);
            let right_len = seg_len(spec.right);
            let title_len = seg_len(spec.title);
            if right_len > 0 && title_len + 1 + right_len <= inner {
                put_segs(ctx.buf, x + 2, cy, title_len as u16, spec.title);
                put_right(ctx.buf, x + width - 2, cy, spec.right);
            } else {
                let min_title = title_len.min(inner.saturating_sub(4).min(18));
                let right_room = if right_len > 0 {
                    inner.saturating_sub(min_title + 1)
                } else {
                    0
                };
                if right_room >= 4 {
                    let right = fit_segs(spec.right, right_room, pal);
                    let r_len = seg_len(&right);
                    let title = fit_segs(spec.title, inner.saturating_sub(r_len + 1), pal);
                    put_segs(ctx.buf, x + 2, cy, inner.saturating_sub(r_len + 1) as u16, &title);
                    put_right(ctx.buf, x + width - 2, cy, &right);
                } else {
                    let title = fit_segs(spec.title, inner, pal);
                    put_segs(ctx.buf, x + 2, cy, inner as u16, &title);
                }
            }
        } else {
            let row = &spec.rows[row_idx - 1];
            if !flat && let Some(surface) = row.bg.or(spec.fill) {
                surface.paint(ctx.buf, rect);
            }
            put_segs(ctx.buf, x + 2, cy, width.saturating_sub(4), &row.segs);
        }
    }
}

/// Draws a framed pane at `(x, y)`, clipping rows outside `ctx.clip`.
pub fn draw_frame(ctx: &mut FrameCtx, x: u16, y: i32, width: u16, spec: &FrameSpec) {
    if width < 2 {
        return;
    }
    let edge = ctx.pal.fg(spec.edge);
    let height = spec.rows.len() + 2;
    for row_idx in 0..height {
        let row_y = y + row_idx as i32;
        if row_y < i32::from(ctx.clip.top()) || row_y >= i32::from(ctx.clip.bottom()) {
            continue;
        }
        let cy = row_y as u16;
        if row_idx == 0 {
            let line = format!("╭{}╮", "─".repeat(usize::from(width) - 2));
            put_str(ctx.buf, x, cy, width, &line, edge);
            draw_title(ctx, x, cy, width, spec);
        } else if row_idx == height - 1 {
            put_str(ctx.buf, x, cy, 1, "╰", edge);
            draw_bottom(ctx, x + 1, cy, width - 2, spec);
            put_str(ctx.buf, x + width - 1, cy, 1, "╯", edge);
        } else {
            draw_row(ctx, x, cy, width, &spec.rows[row_idx - 1], spec.fill, edge);
        }
    }
}

fn draw_title(ctx: &mut FrameCtx, x: u16, cy: u16, width: u16, spec: &FrameSpec) {
    let pal = ctx.pal;
    let inner = usize::from(width).saturating_sub(4);
    if inner < 3 {
        return;
    }
    let raw_t = seg_len(spec.title);
    let raw_r = seg_len(spec.right);
    let t_padded = raw_t + 2;
    let r_padded = if raw_r > 0 { raw_r + 2 } else { 0 };
    let pad_runs = |runs: &[(String, Style)]| {
        let mut out = Vec::with_capacity(runs.len() + 2);
        out.push((" ".to_owned(), pal.text()));
        out.extend(runs.iter().cloned());
        out.push((" ".to_owned(), pal.text()));
        out
    };
    if r_padded == 0 {
        let fitted = fit_segs(spec.title, inner.saturating_sub(2), pal);
        let title = pad_runs(&fitted);
        put_segs(ctx.buf, x + 2, cy, inner as u16, &title);
        return;
    }
    if t_padded + 1 + r_padded <= inner {
        let title = pad_runs(spec.title);
        let right = pad_runs(spec.right);
        put_segs(ctx.buf, x + 2, cy, t_padded as u16, &title);
        put_right(ctx.buf, x + width - 2, cy, &right);
        return;
    }
    let min_title = t_padded.min(inner.saturating_sub(4).min(20));
    let right_room = inner.saturating_sub(min_title + 1);
    if right_room < 5 {
        let fitted = fit_segs(spec.title, inner.saturating_sub(2), pal);
        let title = pad_runs(&fitted);
        put_segs(ctx.buf, x + 2, cy, inner as u16, &title);
        return;
    }
    let fitted_r = fit_segs(spec.right, right_room.saturating_sub(2), pal);
    let right = pad_runs(&fitted_r);
    let actual_r = seg_len(&right);
    let title_room = inner.saturating_sub(actual_r + 1);
    let fitted_t = fit_segs(spec.title, title_room.saturating_sub(2), pal);
    let title = pad_runs(&fitted_t);
    put_segs(ctx.buf, x + 2, cy, title_room as u16, &title);
    put_right(ctx.buf, x + width - 2, cy, &right);
}

fn fit_segs(segs: &[(String, Style)], width: usize, pal: Palette) -> Vec<(String, Style)> {
    if seg_len(segs) <= width {
        return segs.to_vec();
    }
    if width == 0 {
        return Vec::new();
    }
    let limit = width - 1;
    let mut out = Vec::new();
    let mut used = 0usize;
    let mut tail = pal.dim();
    'outer: for (text, style) in segs {
        let mut part = String::new();
        for (glyph, glyph_width) in graphemes(text) {
            if used + glyph_width > limit {
                if !part.is_empty() {
                    out.push((part, *style));
                }
                tail = *style;
                break 'outer;
            }
            part.push_str(glyph);
            used += glyph_width;
        }
        if !part.is_empty() {
            tail = *style;
            out.push((part, *style));
        }
    }
    out.push(("…".to_owned(), tail));
    out
}

fn draw_row(ctx: &mut FrameCtx, x: u16, cy: u16, width: u16, row: &FrameRow, tint: Option<Wash>, edge: Style) {
    let bg = row.bg.or(tint);
    if let Some(surface) = bg {
        surface.paint(ctx.buf, Rect::new(x + 1, cy, width - 2, 1));
    }
    put_str(ctx.buf, x, cy, 1, "│", edge);
    put_str(ctx.buf, x + width - 1, cy, 1, "│", edge);
    put_segs(ctx.buf, x + 2, cy, width.saturating_sub(4), &row.segs);
}

fn draw_bottom(ctx: &mut FrameCtx, x: u16, cy: u16, width: u16, spec: &FrameSpec) {
    let pal = ctx.pal;
    let edge = pal.fg(spec.edge);
    let Some(hue) = spec.sweep else {
        put_str(ctx.buf, x, cy, width, &"─".repeat(usize::from(width)), edge);
        return;
    };
    if ctx.motion != Motion::Full || width == 0 {
        put_str(ctx.buf, x, cy, width, &"─".repeat(usize::from(width)), edge);
        return;
    }
    let n = usize::from(width).max(8);
    let band = 10_i32;
    let phase = (ctx.tick_ms as f64 / 1200.0).fract();
    let pos = ((phase * (n + 10) as f64).floor() as i32) - band;
    for i in 0..i32::from(width) {
        let style = if i >= pos && i < pos + band {
            let at_edge = i - pos < 3 || pos + band - i < 3;
            let base = pal.fg(hue);
            if at_edge {
                base
            } else {
                base.add_modifier(Modifier::BOLD)
            }
        } else {
            edge
        };
        put_str(ctx.buf, x + i as u16, cy, 1, "─", style);
    }
}
