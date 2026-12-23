//! One line token style: plain and small.

use crate::kit::{Block, RuleLine};
use crate::styles::DrawCtx;
use crate::styles::tokens::{TokenLook, TokenView, acts, done, head, line, narrow, stop};

/// One line token style.
pub struct Line;

impl TokenLook for Line {
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut left = head(view, ctx, pal);
        if let Some(d) = &view.d {
            left.push((format!("   {d}"), pal.text()));
        }
        if let Some(tok) = &view.tok {
            left.push((" · ".to_owned(), pal.line()));
            left.push((tok.clone(), pal.text()));
            left.push((" tokens".to_owned(), pal.line()));
        }
        if !narrow(width)
            && let Some(tps) = &view.tps
        {
            left.push((" · ".to_owned(), pal.line()));
            left.push((tps.clone(), pal.text()));
            left.push((" tok/s".to_owned(), pal.line()));
        }
        vec![line(left, stop(pal), width, pal)]
    }

    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut left = done(view, pal);
        if let Some(tok) = &view.tok {
            left.push((" · ".to_owned(), pal.line()));
            left.push((tok.clone(), pal.ink()));
            left.push((" tokens · ".to_owned(), pal.line()));
        }
        if !narrow(width)
            && let Some(cache) = &view.cache
        {
            left.push((cache.clone(), pal.ink()));
            left.push((" cached · ".to_owned(), pal.line()));
        }
        if let Some(cost) = &view.cost {
            left.push((cost.clone(), pal.ok()));
        }
        let right = if !view.acts || narrow(width) {
            Vec::new()
        } else {
            acts(pal)
        };
        vec![Block::Rule(RuleLine { left, right })]
    }
}
