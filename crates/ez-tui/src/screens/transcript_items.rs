//! How each kind of transcript item looks.

use ez_protocol::Motion;
use ratatui::style::{Modifier, Style};

use crate::kit::{Block, FrameBlock, FrameRow, Line, Segs, Wash, plain, wrap_segs};
use crate::markdown::{self, inline};
use crate::prompt::wrap::wrap;
use crate::screens::transcript_plan::{render_building, render_plan, render_todo};
use crate::store::{AppState, Mark, TranscriptItem};
use crate::styles::DrawCtx;
use crate::styles::{thinking, tokens};
use crate::theme::{Hue, Palette};

/// What an item needs to know of the frame it is drawn in.
pub(super) struct RenderCtx {
    pub(super) w: usize,
    pub(super) timestamps: bool,
    pub(super) tick_ms: u64,
    pub(super) motion: Motion,
}

/// Adds the blocks of one item.
pub(super) fn render_item(
    blocks: &mut Vec<Block>,
    item: &TranscriptItem,
    state: &AppState,
    ctx: &RenderCtx,
    pal: Palette,
    draw_ctx: &DrawCtx,
) {
    match item {
        TranscriptItem::User { text, steer: true, .. } => render_steer(blocks, text, ctx, pal),
        TranscriptItem::User { at, text, .. } => render_user(blocks, at, text, ctx, pal),
        TranscriptItem::Thinking { .. } => {
            if let Some(blocks_out) = thinking::blocks_for(state, item, draw_ctx.width, draw_ctx) {
                blocks.extend(blocks_out);
            }
        }
        TranscriptItem::Reply { at, text } => render_reply(blocks, at, text, ctx, pal),
        TranscriptItem::Tool { .. } => {
            blocks.extend(crate::styles::tools::blocks_for(state, item, draw_ctx.width, draw_ctx));
        }
        TranscriptItem::Notice { mark, text, .. } => {
            let sign = |sign: &str, hue: Hue| {
                let lit = if pal.is_lit() {
                    format!(" {sign} ")
                } else {
                    sign.to_owned()
                };
                (lit, pal.badge(hue, 0.26, pal.fg(pal.hue_color(hue))))
            };
            let sign = match mark {
                Mark::Note => ("·".to_owned(), pal.line()),
                Mark::Back => sign("↺", Hue::Warn),
                Mark::Switch => sign("⇄", Hue::Vio),
            };
            let mut segs = vec![sign, (" ".to_owned(), pal.text())];
            segs.extend(inline(text, pal.soft(), pal));
            blocks.extend(wrap_segs(&segs, ctx.w, 0, pal).into_iter().map(plain));
        }
        TranscriptItem::Plan { at, plan, state, .. } => render_plan(blocks, at, plan, state, ctx, pal),
        TranscriptItem::Building { at, mode, .. } => render_building(blocks, at, *mode, ctx, pal),
        TranscriptItem::Todo { at, steps } => {
            // Nothing turns when nobody works.
            let motion = if state.view.is_busy() { ctx.motion } else { Motion::Off };
            render_todo(blocks, at, steps, motion, ctx, pal);
        }
        TranscriptItem::Error { message, retryable } => {
            super::transcript_approval::render_error(blocks, message, *retryable, ctx.w, pal);
        }
        TranscriptItem::TurnEnd { .. } => {
            if let Some(end) = tokens::end_blocks(state, item, draw_ctx.width, draw_ctx) {
                blocks.extend(end);
            }
        }
    }
}

fn right_time(at: &str, timestamps: bool) -> &str {
    if timestamps { at } else { "" }
}

fn lr(mut left: Segs, right: &str, right_style: Style, width: usize, pal: Palette) -> Segs {
    let left_len: usize = left.iter().map(|(s, _)| s.chars().count()).sum();
    let right_len = right.chars().count();
    let gap = width.saturating_sub(left_len + right_len).max(1);
    left.push((" ".repeat(gap), pal.text()));
    if right_len > 0 {
        left.push((right.to_owned(), right_style));
    }
    left
}

fn render_user(blocks: &mut Vec<Block>, at: &str, text: &str, ctx: &RenderCtx, pal: Palette) {
    let iw = ctx.w.saturating_sub(4).max(1);
    // Wrapped as the prompt wraps it, so a message looks the way it was written.
    let wrapped = wrap(&text.replace('\t', "  "), 0, iw.saturating_sub(12).max(1));
    let mut rows: Vec<Segs> = Vec::new();
    for (idx, line) in wrapped.lines.iter().enumerate() {
        let body = (line.trim_end().to_owned(), pal.ink());
        rows.push(if idx == 0 {
            let first = vec![("› ".to_owned(), pal.acc_bold()), body];
            lr(first, right_time(at, ctx.timestamps), pal.line(), iw, pal)
        } else {
            vec![("  ".to_owned(), pal.text()), body]
        });
    }
    let card = Wash::or((Hue::Acc, 0.34), (Hue::Vio, 0.16), pal.s2, pal);
    let card = |segs: Segs| {
        Block::Line(Line {
            segs,
            bg: Some(card),
            pad: 2,
            from: 0,
        })
    };
    blocks.push(card(Vec::new()));
    for segs in rows {
        blocks.push(card(segs));
    }
    blocks.push(card(Vec::new()));
}

/// A message sent into the running turn, in a frame of its own so it does not read as a new turn.
fn render_steer(blocks: &mut Vec<Block>, text: &str, ctx: &RenderCtx, pal: Palette) {
    let wrapped = wrap(&text.replace('\t', "  "), 0, ctx.w.saturating_sub(4).max(1));
    let row = |line: String| FrameRow {
        segs: vec![(line, pal.ink())],
        bg: None,
    };
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.edge(Hue::Warn),
        fill: Some(pal.faint(Hue::Warn).into()),
        title: vec![
            ("steer".to_owned(), pal.warn().add_modifier(Modifier::BOLD)),
            ("  read before the next step".to_owned(), pal.line()),
        ],
        right: Vec::new(),
        rows: wrapped.lines.into_iter().map(row).collect(),
        sweep: None,
    }));
}

/// With one member there is nobody to tell apart, so a reply has no name over it, only its time.
fn render_reply(blocks: &mut Vec<Block>, at: &str, text: &str, ctx: &RenderCtx, pal: Palette) {
    if ctx.timestamps {
        blocks.push(plain(lr(Vec::new(), at, pal.line(), ctx.w, pal)));
    }
    blocks.extend(markdown::draw(text, ctx.w, pal));
}
