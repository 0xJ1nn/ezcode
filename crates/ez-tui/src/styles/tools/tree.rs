//! Tree tool style: dot and branch; least ink, easy to copy.

use ez_protocol::Motion;
use ratatui::style::{Modifier, Style};

use super::paint::{arg_room, churn, counts, fit_line, mark_char, styled, surface_color};
use crate::kit::{Beam, Block, Line, Segs, Travel, clip, lr, seg_len};
use crate::styles::DrawCtx;
use crate::styles::tools::{ToolLook, ToolView};
use crate::theme::{Hue, Palette};

/// Tree tool style.
pub struct Tree;

impl ToolLook for Tree {
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let color = pal.hue_color(view.hue);
        let mark = mark_char(view, ctx, true).to_string();
        let arg_limit = arg_room(view, width, pal, view.verb.chars().count() + 4);
        let (verb, gap) = if pal.is_lit() {
            (format!(" {} ", view.verb), " ")
        } else {
            (view.verb.clone(), "  ")
        };
        let mut left = vec![
            (format!("{mark} "), pal.fg(color)),
            (verb, pal.badge(view.hue, 0.3, pal.ink_bold())),
            (format!("{gap}{}", clip(&view.arg, arg_limit)), arg_style(view, pal)),
        ];
        left.extend(counts(view, pal));
        left.extend(churn(view, pal));
        let mut right = Vec::new();
        if let Some((label, _)) = view.link {
            right.push((label.to_owned(), pal.dim().add_modifier(Modifier::UNDERLINED)));
            right.push(("  ".to_owned(), pal.text()));
        }
        if let Some(d) = &view.d {
            right.push((d.clone(), pal.line()));
        }
        let plain_line = |segs, bg: Option<_>, from| Block::Line(Line { segs, bg, pad: 0, from });
        let mut out = vec![plain_line(head(left, right, view, usize::from(width), ctx), None, 0)];
        let room = usize::from(width).saturating_sub(4);
        let result = view.result.iter().map(|result| {
            let style = match view.hue {
                Hue::Err => pal.err(),
                _ if pal.is_lit() => pal.fg(color),
                _ => pal.dim(),
            };
            (fit_line(vec![(result.clone(), style)], room, pal), None)
        });
        let lines = view.lines.iter().map(|line| {
            (
                fit_line(styled(line, view.hue, pal), room, pal),
                surface_color(line.bg, pal),
            )
        });
        let branch = if pal.is_lit() {
            pal.fg(pal.glow(view.hue, 0.55))
        } else {
            pal.line()
        };
        for (index, (segs, bg)) in result.chain(lines).enumerate() {
            let lead = if index == 0 { "  └ " } else { "    " };
            let mut full = vec![(lead.to_owned(), branch)];
            full.extend(segs);
            out.push(plain_line(full, bg, if bg.is_some() { 4 } else { 0 }));
        }
        out
    }
}

/// The step on the left, its time on the right. While it runs, a light travels through the room between them.
fn head(mut left: Segs, right: Segs, view: &ToolView, width: usize, ctx: &DrawCtx) -> Segs {
    const LONGEST: usize = 40;
    let pal = ctx.pal;
    let room = width.saturating_sub(seg_len(&left) + seg_len(&right) + 5).min(LONGEST);
    if !view.run || !pal.is_lit() || room <= 4 {
        return lr(left, right, width, pal);
    }
    let travel = if ctx.motion == Motion::Full {
        Travel::at(ctx.tick_ms, 34, room)
    } else {
        Travel::STILL
    };
    let beam = Beam {
        hues: &[view.hue],
        k: 0.3,
        sign: '─',
        travel,
    };
    left.push(("  ".to_owned(), pal.text()));
    left.extend(beam.segs(room, pal));
    lr(left, right, width, pal)
}

fn arg_style(view: &ToolView, pal: Palette) -> Style {
    match view.arg_hue {
        Some(hue) => pal.fg(pal.hue_color(hue)),
        None if pal.is_lit() => pal.ink(),
        None => pal.text(),
    }
}
