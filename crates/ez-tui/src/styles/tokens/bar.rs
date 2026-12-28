//! Token bar style: see what was cached, new and written.

use ez_protocol::Motion;

use crate::kit::{Block, Segs, plain};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenLook, TokenView, done, head, line, narrow, short, stop};
use crate::theme::{Hue, Palette, mix};

/// Token bar style.
pub struct TokenBar;

const PARTS: [(&str, Hue); 3] = [("cached", Hue::Ok), ("new", Hue::Acc), ("written", Hue::Vio)];

impl TokenLook for TokenBar {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let n: usize = if narrow(width) { 16 } else { 28 };
        let k = ((n as f64) * (0.3 + view.p.clamp(0.0, 1.0) * 0.7).min(1.0))
            .round()
            .max(4.0) as usize;
        let mut left = head(view, ctx, pal);
        left.push(("  ".to_owned(), pal.text()));
        if view.split.iter().sum::<u64>() > 0 {
            let mut bar = bar_segs(view.split, k, pal);
            if pal.is_lit() && ctx.motion == Motion::Full {
                pass_light(&mut bar, ctx.tick_ms, pal);
            }
            left.extend(bar);
            let track = if pal.is_lit() {
                pal.fg(pal.glow(view.hue, 0.2))
            } else {
                pal.rule()
            };
            left.push(("▆".repeat(n.saturating_sub(k)), track));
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
    let parts = cells.into_iter().zip(PARTS);
    if !pal.is_lit() {
        return parts
            .map(|(count, (_, hue))| ("▆".repeat(count), pal.fg(pal.hue_color(hue))))
            .collect();
    }
    // Each part leans towards the hue after its own, so the bar reads as one run of light.
    parts
        .flat_map(|(count, (_, hue))| {
            let next = match hue {
                Hue::Ok => pal.cyan,
                Hue::Acc => pal.vio,
                _ => pal.rose,
            };
            let own = pal.hue_color(hue);
            (0..count).map(move |at| {
                let color = mix(own, next, at as f32 / count.max(1) as f32 * 0.6);
                ("▆".to_owned(), pal.fg(color))
            })
        })
        .collect()
}

/// A short light that runs along the bar while tokens come in.
fn pass_light(bar: &mut Segs, tick_ms: u64, pal: Palette) {
    const TAIL: usize = 7;
    let head = (tick_ms / 36) as usize % (bar.len() + 26);
    for (at, (_, style)) in bar.iter_mut().enumerate() {
        let Some(behind) = head.checked_sub(at).filter(|behind| *behind < TAIL) else {
            continue;
        };
        if let Some(color) = style.fg {
            *style = pal.fg(mix(color, pal.ink, 0.6 * (1.0 - behind as f32 / TAIL as f32)));
        }
    }
}
