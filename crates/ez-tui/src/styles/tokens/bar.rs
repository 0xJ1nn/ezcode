//! Token bar style: see what was cached, new and written.

use crate::kit::{Block, Segs, plain};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenStyle, TokenView, done, head, line, narrow, short, stop};
use crate::theme::{Hue, Palette};

/// Token bar style.
pub struct TokenBar;

const PARTS: [(&str, Hue); 3] = [("cached", Hue::Ok), ("new", Hue::Acc), ("written", Hue::Vio)];

impl TokenStyle for TokenBar {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let n: usize = if narrow(width) { 16 } else { 28 };
        let k = ((n as f64) * (0.3 + view.p.clamp(0.0, 1.0) * 0.7).min(1.0))
            .round()
            .max(4.0) as usize;
        let mut left = head(view, ctx, pal);
        left.push(("  ".to_owned(), pal.text()));
        if view.split.iter().sum::<u64>() > 0 {
            left.extend(bar_segs(view.split, k, pal));
            left.push(("▆".repeat(n.saturating_sub(k)), pal.rule()));
        }
        if let Some(tok) = &view.tok {
            left.push((format!("  {tok}"), pal.ink_bold()));
        }
        vec![line(left, stop(pal), width, pal)]
    }

    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let n: usize = if narrow(width) { 16 } else { 28 };
        let mut left = done(view, pal);
        let has_split = view.split.iter().sum::<u64>() > 0;
        if has_split {
            left.extend(bar_segs(view.split, n, pal));
        }
        if let Some(tok) = &view.tok {
            left.push((format!("  {tok}"), pal.ink_bold()));
        }
        if let Some(cost) = &view.cost {
            left.push((format!("  {cost}"), pal.ok()));
        }
        let mut parts: Segs = Vec::new();
        for (index, (name, hue)) in PARTS.iter().enumerate() {
            parts.push(("■ ".to_owned(), pal.fg(pal.hue_color(*hue))));
            parts.push((short(view.split[index]), pal.text()));
            parts.push((format!(" {name}   "), pal.line()));
        }
        let mut out = vec![line(left, Vec::new(), width, pal)];
        if has_split {
            out.push(plain(parts));
        }
        out
    }
}

fn bar_segs(split: [u64; 3], n: usize, pal: Palette) -> Segs {
    let sum: u64 = split.iter().sum::<u64>().max(1);
    let mut cells: Vec<usize> = split
        .iter()
        .map(|value| {
            if *value > 0 {
                (((*value as f64 / sum as f64) * n as f64).round() as usize).max(1)
            } else {
                0
            }
        })
        .collect();
    let max_index = cells
        .iter()
        .enumerate()
        .max_by_key(|(_, count)| **count)
        .map_or(0, |(index, _)| index);
    let used: usize = cells.iter().sum();
    if n >= used {
        cells[max_index] += n - used;
    }
    cells
        .into_iter()
        .enumerate()
        .map(|(index, count)| ("▆".repeat(count), pal.fg(pal.hue_color(PARTS[index].1))))
        .collect()
}
