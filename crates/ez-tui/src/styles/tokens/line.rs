//! Subtle tinted metadata strip: live and final speed, model, cache and cost on one clean row.

use ez_protocol::Look;
use ratatui::style::Modifier;

use crate::kit::{Block, Line as KitLine, Segs, Wash, lr, seg_len};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenLook, TokenView, acts, done, head, hue_on_tint, narrow, stop};
use crate::theme::{Hue, Palette};

/// Subtle tinted metadata strip style.
pub struct Line;

impl TokenLook for Line {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut left = head(view, ctx, pal);
        if let Some(d) = &view.d {
            sep(&mut left, pal);
            left.push((d.clone(), pal.ink()));
        }
        if !narrow(width)
            && let Some(tps) = &view.tps
        {
            sep(&mut left, pal);
            left.push((format!(" {tps} tok/s "), badge(Hue::Cyan, pal)));
        }
        if let Some(tok) = &view.tok {
            sep(&mut left, pal);
            left.push((format!("{tok} tok"), pal.dim()));
        }
        vec![strip(left, stop(pal), width, pal)]
    }

    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut left: Segs = Vec::new();
        let mark = if view.failed {
            ("✗ ".to_owned(), pal.err().add_modifier(Modifier::BOLD))
        } else {
            ("✓ ".to_owned(), pal.ok().add_modifier(Modifier::BOLD))
        };
        left.push(mark);
        if let Some((mode, hue)) = &view.mode {
            left.push((mode.clone(), pal.fg(pal.hue_color(*hue)).add_modifier(Modifier::BOLD)));
            if let Some(model) = &view.model {
                sep(&mut left, pal);
                left.push((model.clone(), pal.ink()));
            }
            if let Some(d) = &view.d {
                sep(&mut left, pal);
                left.push((d.clone(), pal.dim()));
            }
        } else {
            left = done(view, pal);
        }
        if !narrow(width)
            && let Some(tps) = &view.tps
        {
            sep(&mut left, pal);
            left.push((format!(" {tps} tok/s "), badge(Hue::Cyan, pal)));
        }
        if let Some(tok) = &view.tok {
            sep(&mut left, pal);
            left.push((format!("{tok} tok"), pal.dim()));
        }
        if !narrow(width)
            && let Some(cache) = view.cache.as_deref().filter(|c| *c != "0%")
        {
            sep(&mut left, pal);
            left.push((format!("{cache} cache"), pal.dim()));
        }
        if let Some(cost) = &view.cost {
            sep(&mut left, pal);
            left.push((format!(" {cost} "), badge(Hue::Ok, pal)));
        }
        let right = if !view.acts || narrow(width) {
            Vec::new()
        } else {
            acts(pal)
        };
        vec![strip(left, right, width, pal)]
    }
}

fn sep(segs: &mut Segs, pal: Palette) {
    segs.push((" · ".to_owned(), pal.line()));
}

fn badge(hue: Hue, pal: Palette) -> ratatui::style::Style {
    if pal.is_lit() {
        hue_on_tint(hue, pal, true)
    } else {
        pal.fg(pal.hue_color(hue)).add_modifier(Modifier::BOLD)
    }
}

fn strip(left: Segs, right: Segs, width: u16, pal: Palette) -> Block {
    let pad: u16 = if width > 8 { 1 } else { 0 };
    let inner = usize::from(width.saturating_sub(pad * 2));
    let segs = if !right.is_empty() && seg_len(&left) + seg_len(&right) + 2 <= inner {
        lr(left, right, inner, pal)
    } else {
        left
    };
    let bg = (pal.look != Look::Term16).then_some(Wash::from(pal.s1));
    Block::Line(KitLine { segs, bg, pad, from: 0 })
}
