//! Ledger token style: numbers over labels, easy to scan.

use ratatui::style::{Modifier, Style};

use crate::kit::{Block, RuleLine, Segs, pad, plain, seg_len};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenStyle, TokenView, head, stop};
use crate::theme::Palette;

/// Ledger token style.
pub struct Ledger;

impl TokenStyle for Ledger {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut cols: Vec<(String, &str, Option<Style>)> = Vec::new();
        if let Some(d) = &view.d {
            cols.push((d.clone(), "time", None));
        }
        if let Some(tok) = &view.tok {
            cols.push((tok.clone(), "tokens", None));
        }
        if let Some(tps) = &view.tps {
            cols.push((tps.clone(), "tok/s", None));
        }
        let over = pad_segs(head(view, ctx, pal), pal);
        let under = pad_segs(stop(pal), pal);
        grid(&cols, width, over, under, pal)
    }

    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut cols: Vec<(String, &str, Option<Style>)> = Vec::new();
        if let Some(d) = &view.d {
            cols.push((d.clone(), "time", None));
        }
        if let Some(tok) = &view.tok {
            cols.push((tok.clone(), "tokens", None));
        }
        if let Some(tps) = &view.tps {
            cols.push((tps.clone(), "tok/s", None));
        }
        if let Some(cache) = &view.cache {
            cols.push((cache.clone(), "cached", None));
        }
        if let Some(cost) = &view.cost {
            cols.push((cost.clone(), "cost", Some(pal.ok().add_modifier(Modifier::BOLD))));
        }
        let mut out = vec![Block::Rule(RuleLine {
            left: Vec::new(),
            right: Vec::new(),
        })];
        out.extend(grid(&cols, width, Vec::new(), Vec::new(), pal));
        out
    }
}

fn pad_segs(mut segs: Segs, pal: Palette) -> Segs {
    let len = seg_len(&segs);
    if len < 20 {
        segs.push((" ".repeat(20 - len), pal.text()));
    }
    segs
}

fn grid(cols: &[(String, &str, Option<Style>)], width: u16, over: Segs, under: Segs, pal: Palette) -> Vec<Block> {
    if cols.is_empty() {
        return Vec::new();
    }
    let over_len = seg_len(&over);
    let n = (usize::from(width).saturating_sub(over_len) / cols.len()).min(12);
    let mut values = over;
    let mut labels = under;
    for (value, label, style) in cols {
        values.push((pad(value, n), style.unwrap_or_else(|| pal.ink_bold())));
        labels.push((pad(label, n), pal.line()));
    }
    vec![plain(values), plain(labels)]
}
