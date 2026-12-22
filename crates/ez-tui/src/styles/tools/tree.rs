//! Tree tool style: dot and branch; least ink, easy to copy.

use super::paint::{arg_room, counts, mark_char, styled, surface_color};
use crate::kit::{Block, Line, clip, lr};
use crate::styles::DrawCtx;
use crate::styles::tools::{ToolLook, ToolView};
use crate::theme::Palette;

/// Tree tool style.
pub struct Tree;

impl ToolLook for Tree {
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let hue_style = pal.fg(pal.hue_color(view.hue));
        let mark = mark_char(view, ctx, true).to_string();
        let arg_limit = arg_room(view, width, pal, view.verb.chars().count() + 2);
        let mut left = vec![
            (format!("{mark} "), hue_style),
            (view.verb.clone(), pal.ink_bold()),
            (format!("  {}", clip(&view.arg, arg_limit)), arg_style(view, pal)),
        ];
        left.extend(counts(view, pal));
        let mut right = Vec::new();
        if let Some((label, _)) = view.link {
            right.push((
                label.to_owned(),
                pal.dim().add_modifier(ratatui::style::Modifier::UNDERLINED),
            ));
            right.push(("  ".to_owned(), pal.text()));
        }
        if let Some(d) = &view.d {
            right.push((d.clone(), pal.line()));
        }
        let mut out = vec![Block::Line(Line {
            segs: lr(left, right, usize::from(width), pal),
            bg: None,
            pad: 0,
            from: 0,
        })];
        let mut rows = Vec::new();
        if let Some(result) = &view.result {
            let style = if view.hue == crate::theme::Hue::Err {
                pal.err()
            } else {
                pal.dim()
            };
            rows.push((vec![(result.clone(), style)], None));
        }
        for line in &view.lines {
            rows.push((styled(line, view.hue, pal), surface_color(line.bg, pal)));
        }
        for (index, (segs, bg)) in rows.into_iter().enumerate() {
            let lead = if index == 0 { "  └ " } else { "    " };
            let mut full = vec![(lead.to_owned(), pal.line())];
            full.extend(segs);
            out.push(Block::Line(Line {
                segs: full,
                bg,
                pad: 0,
                from: if bg.is_some() { 4 } else { 0 },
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
