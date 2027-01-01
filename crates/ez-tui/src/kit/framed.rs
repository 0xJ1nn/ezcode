//! Framed pane drawing matching `T.frame` and `T.draw` in the design.

use ez_protocol::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::kit::light::Wash;
use crate::kit::{put_right, put_segs, put_str};
use crate::prompt::wrap::cells;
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
            let right_len: usize = spec.right.iter().map(|(t, _)| cells(t)).sum();
            let avail = usize::from(width).saturating_sub(4 + right_len);
            put_segs(ctx.buf, x + 2, cy, avail as u16, spec.title);
            if !spec.right.is_empty() {
                put_right(ctx.buf, x + width - 2, cy, spec.right);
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
    let mut title: Vec<(String, Style)> = vec![(" ".to_owned(), pal.text())];
    title.extend(spec.title.iter().cloned());
    title.push((" ".to_owned(), pal.text()));
    let right_len: usize = spec.right.iter().map(|(t, _)| cells(t)).sum();
    let reserved = if right_len > 0 { right_len + 2 } else { 0 };
    let avail = usize::from(width).saturating_sub(6 + reserved);
    put_segs(ctx.buf, x + 2, cy, avail as u16, &title);
    if !spec.right.is_empty() {
        let mut right: Vec<(String, Style)> = vec![(" ".to_owned(), pal.text())];
        right.extend(spec.right.iter().cloned());
        right.push((" ".to_owned(), pal.text()));
        put_right(ctx.buf, x + width - 2, cy, &right);
    }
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
