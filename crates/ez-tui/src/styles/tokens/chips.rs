//! Chips token style: each number in its own colour.

use crate::kit::{Block, Segs};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenLook, TokenView, acts, head, hue_on_tint, line, narrow, stop};
use crate::theme::{Hue, Palette};

/// Chips token style.
pub struct Chips;

impl TokenLook for Chips {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let n = narrow(width);
        let mut left = head(view, ctx, pal);
        left.push(("  ".to_owned(), pal.text()));
        let mut chips: Vec<(String, String, Hue)> = Vec::new();
        if let Some(d) = &view.d {
            chips.push((d.clone(), String::new(), Hue::Acc));
        }
        if let Some(tok) = &view.tok {
            chips.push((
                tok.clone(),
                if n { String::new() } else { "tokens".to_owned() },
                Hue::Vio,
            ));
        }
        if !n && let Some(tps) = &view.tps {
            chips.push((tps.clone(), "tok/s".to_owned(), Hue::Warn));
        }
        left.extend(chip_segs(&chips, pal));
        vec![line(left, stop(pal), width, pal)]
    }

    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let n = narrow(width);
        let mut chips: Vec<(String, String, Hue)> = Vec::new();
        if let Some(d) = &view.d {
            chips.push((d.clone(), String::new(), Hue::Acc));
        }
        if let Some(tok) = &view.tok {
            chips.push((
                tok.clone(),
                if n { String::new() } else { "tokens".to_owned() },
                Hue::Vio,
            ));
        }
        if let Some(cache) = &view.cache {
            chips.push((cache.clone(), "cached".to_owned(), Hue::Cyan));
        }
        if let Some(cost) = &view.cost {
            chips.push((cost.clone(), String::new(), Hue::Ok));
        }
        let left = chip_segs(&chips, pal);
        let right = if !view.acts || n { Vec::new() } else { acts(pal) };
        vec![line(left, right, width, pal)]
    }
}

fn chip_segs(chips: &[(String, String, Hue)], pal: Palette) -> Segs {
    let mut out = Vec::new();
    for (value, unit, hue) in chips {
        out.push((format!(" {value}"), hue_on_tint(*hue, pal, true)));
        let unit_text = if unit.is_empty() {
            " ".to_owned()
        } else {
            format!(" {unit} ")
        };
        out.push((unit_text, hue_on_tint(*hue, pal, false)));
        out.push((" ".to_owned(), pal.text()));
    }
    out
}
