//! Speed trace token style: the speed as a moving line.

use ratatui::style::{Modifier, Style};

use crate::kit::{Block, Segs};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenLook, TokenView, acts, done, head, line, narrow, stop};
use crate::theme::{Hue, Palette};

/// Speed trace token style.
pub struct Trace;

const SPARK: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

impl TokenLook for Trace {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let k = if ctx.motion == ez_protocol::Motion::Full {
            ctx.tick_ms / 160
        } else {
            3
        };
        let mut left = head(view, ctx, pal);
        left.push(("  ".to_owned(), pal.text()));
        left.extend(row(view, width, Hue::Warn, k as f64, pal));
        vec![line(left, stop(pal), width, pal)]
    }

    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut left = done(view, pal);
        left.extend(row(view, width, Hue::Line, 3.0, pal));
        if let Some(cost) = &view.cost {
            left.push((format!("   {cost}"), pal.ok()));
        }
        let right = if !view.acts || narrow(width) {
            Vec::new()
        } else {
            acts(pal)
        };
        vec![line(left, right, width, pal)]
    }
}

fn row(view: &TokenView, width: u16, hue: Hue, k: f64, pal: Palette) -> Segs {
    let n = narrow(width);
    let mut out = Vec::new();
    if let Some(tps) = &view.tps {
        out.extend(spark(if n { 12 } else { 24 }, k, hue, pal));
        out.push((format!("  {tps}"), pal.ink_bold()));
        out.push((" tok/s".to_owned(), pal.line()));
    }
    if let Some(tok) = &view.tok {
        out.push((format!("   {tok}"), pal.ink()));
        if !n {
            out.push((" tokens".to_owned(), pal.line()));
        }
    }
    out
}

fn spark(n: usize, k: f64, hue: Hue, pal: Palette) -> Segs {
    let base = pal.fg(pal.hue_color(hue));
    let bold = base.add_modifier(Modifier::BOLD);
    (0..n)
        .map(|i| {
            let fi = i as f64;
            let level = ((0.55 + 0.28 * (fi + k) * 0.9_f64.sin() + 0.17 * (fi + k) * 2.3_f64.sin()) * 8.0)
                .floor()
                .clamp(0.0, 7.0) as usize;
            let style: Style = if i > n.saturating_sub(4) { bold } else { base };
            (SPARK[level].to_string(), style)
        })
        .collect()
}
