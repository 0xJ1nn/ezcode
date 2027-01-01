//! Columns tool style: time, step and result in columns.

use ratatui::style::Modifier;

use super::paint::{arg_room, counts, fit_line, mark_char, result_segs, styled, surface_color};
use crate::kit::{Block, Line, clip, pad, seg_len};
use crate::styles::DrawCtx;
use crate::styles::tools::{ToolLook, ToolView};
use crate::theme::Palette;

/// Columns tool style.
pub struct Columns;

impl ToolLook for Columns {
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let hue_style = pal.fg(pal.hue_color(view.hue)).add_modifier(Modifier::BOLD);
        let mark = mark_char(view, ctx, false).to_string();
        let mut lead = Vec::new();
        if let Some(t) = &view.t {
            let shown: String = t.chars().take(5).collect();
            lead.push((format!("{shown}  "), pal.line()));
        }
        lead.push((format!("{mark} "), pal.fg(pal.hue_color(view.hue))));
        lead.push((pad(&view.verb, 10), hue_style));
        let mut right = counts(view, pal);
        right.push(("  ".to_owned(), pal.text()));
        right.extend(result_segs(view, pal));
        let arg_limit = arg_room(view, width, pal, seg_len(&lead));
        let arg = clip(&view.arg, arg_limit);
        let dots = usize::from(width)
            .saturating_sub(seg_len(&lead))
            .saturating_sub(arg.chars().count())
            .saturating_sub(seg_len(&right))
            .saturating_sub(1)
            .max(1);
        let mut segs = lead;
        segs.push((arg, arg_style(view, pal)));
        segs.push((format!(" {}", "·".repeat(dots)), pal.rule()));
        segs.extend(right);
        let mut out = vec![Block::Line(Line {
            segs,
            bg: None,
            pad: 0,
            from: 0,
        })];
        let room = usize::from(width).saturating_sub(9);
        for line in &view.lines {
            let bg = surface_color(line.bg, pal);
            let mut full = vec![(" ".repeat(9), pal.text())];
            full.extend(fit_line(styled(line, view.hue, pal), room, pal));
            out.push(Block::Line(Line {
                segs: full,
                bg,
                pad: 0,
                from: if bg.is_some() { 9 } else { 0 },
            }));
        }
        out
    }
}

fn arg_style(view: &ToolView, pal: Palette) -> ratatui::style::Style {
    match view.arg_hue {
        Some(hue) => pal.fg(pal.hue_color(hue)),
        None => pal.text(),
    }
}
