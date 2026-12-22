//! Styled transcript item rendering matching `brand/tui/src/transcript.js`.

use std::rc::Rc;

use ez_core::{Look, Motion};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{
    Block, FrameBlock, FrameCtx, FrameRow, FrameSpec, Line, RuleLine, Segs, draw_frame, plain, put_segs, put_segs_on,
    put_str, tint_rect,
};
use crate::markdown::{self, inline};
use crate::prompt::wrap::wrap;
use crate::screens::drawn::Frame;
use crate::store::{AppState, Mark, TranscriptItem};
use crate::styles::DrawCtx;
use crate::styles::{thinking, tokens};
use crate::theme::{Hue, Palette};

pub(super) struct RenderCtx {
    pub(super) w: usize,
    pub(super) timestamps: bool,
    pub(super) tick_ms: u64,
    pub(super) motion: Motion,
}

/// Renders transcript items bottom-up inside `area`, returning `(total_lines, view_rows, start_offset)`.
pub fn draw_transcript(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) -> (usize, usize, usize) {
    let ctx = RenderCtx {
        w: usize::from(area.width).max(1),
        timestamps: state.timestamps,
        tick_ms: state.tick_ms,
        motion: state.motion,
    };
    // Each section is an item with the gap under it; only the ones in sight are drawn below.
    let mut sections: Vec<(Rc<Vec<Block>>, usize)> = Vec::new();
    let mut section_hits: Vec<(usize, usize, String)> = Vec::new();
    let mut whole_hits: Vec<(usize, String)> = Vec::new();
    let mut acts = None;
    let mut drawn = std::mem::take(&mut state.view.drawn);
    {
        let draw_ctx = DrawCtx {
            buf: &mut *buf,
            pal,
            width: area.width,
            tick_ms: state.tick_ms,
            motion: state.motion,
        };
        let frame = Frame {
            width: ctx.w,
            look: state.look,
            timestamps: state.timestamps,
            styles: state.styles.clone(),
        };
        drawn.begin(frame, state.view.transcript.len());
        let is_end = |item: &TranscriptItem| matches!(item, TranscriptItem::TurnEnd { .. });
        let last_end = state
            .view
            .transcript
            .iter()
            .rposition(is_end)
            .filter(|_| !state.view.is_busy());
        for (idx, item) in state.view.transcript.iter().enumerate() {
            if idx > 0 {
                sections.push((Rc::new(vec![plain(Vec::new())]), 1));
            }
            let section = sections.len();
            let item_drawn = drawn.get(idx, item, last_end == Some(idx), || {
                let mut blocks = Vec::new();
                render_item(&mut blocks, item, state, &ctx, pal, &draw_ctx);
                blocks
            });
            match item {
                TranscriptItem::Thinking { .. } if !item_drawn.blocks.is_empty() => {
                    section_hits.push((section, 0, format!("think:{idx}")));
                }
                TranscriptItem::Reply { .. } => {
                    let blocks = item_drawn.blocks.iter().enumerate();
                    let frames = blocks.filter(|(_, block)| matches!(block, Block::Frame(_)));
                    let hits = frames
                        .zip(0..)
                        .map(|((at, _), code)| (section, at, format!("copy:{idx}:{code}")));
                    section_hits.extend(hits);
                }
                TranscriptItem::Tool {
                    name,
                    arg,
                    failed: false,
                    ..
                } if matches!(name.as_str(), "edit" | "write") => {
                    whole_hits.push((section, format!("files:open:{arg}")));
                }
                TranscriptItem::Tool { output: Some(_), .. } => whole_hits.push((section, format!("tool:{idx}"))),
                TranscriptItem::TurnEnd { .. } if last_end == Some(idx) => acts = Some(section),
                _ => {}
            }
            sections.push((item_drawn.blocks, item_drawn.height));
        }
        let mut last: Vec<Block> = Vec::new();
        if state.view.turn_active && state.view.pending_approval.is_none() {
            last.push(plain(Vec::new()));
            last.extend(tokens::run_blocks(state, area.width, &draw_ctx));
        }
        if let Some(ask) = &state.view.pending_approval {
            last.push(plain(Vec::new()));
            super::transcript_approval::render_approval(&mut last, ask, &state.view.cwd, ctx.w, pal);
        }
        if sections.is_empty() && !last.is_empty() {
            last.remove(0);
        }
        let height = last.iter().map(Block::height).sum();
        sections.push((Rc::new(last), height));
    }
    state.view.drawn = drawn;
    let total: usize = sections.iter().map(|(_, height)| height).sum();
    let view = usize::from(area.height);
    let max_off = total.saturating_sub(view);
    if state.view.scroll > 0 {
        // Someone reading further up keeps their place while new lines arrive below.
        state.view.scroll += total.saturating_sub(state.view.lines_drawn);
    }
    state.view.lines_drawn = total;
    state.view.scroll = state.view.scroll.min(max_off);
    let off = state.view.scroll;
    let start = max_off.saturating_sub(off);
    let end = start.saturating_add(view);
    let mut row = 0usize;
    for (index, (blocks, height)) in sections.iter().enumerate() {
        if row + height <= start || row >= end {
            row += height;
            continue;
        }
        let first = row.max(start);
        let shown = (row + height).min(end) - first;
        let place = Rect::new(area.x, area.y + (first - start) as u16, area.width, shown as u16);
        for (_, target) in whole_hits.iter().filter(|(section, _)| *section == index) {
            state.add_hit(place, target.clone());
        }
        for (block_index, block) in blocks.iter().enumerate() {
            let hit = section_hits
                .iter()
                .find(|(section, at, _)| (*section, *at) == (index, block_index));
            if row >= start
                && row < end
                && let Some((_, _, target)) = hit
            {
                let y = area.y + (row - start) as u16;
                state.add_hit(Rect::new(area.x, y, area.width, 1), target.clone());
            }
            draw_block(buf, block, Place { area, row, start, end }, &ctx, pal);
            row += block.height();
        }
        if acts == Some(index) {
            for word in ["copy", "retry", "fork"] {
                if let Some(spot) = find_word(buf, place, word) {
                    state.add_hit(spot, format!("turn:{word}"));
                }
            }
        }
    }
    if let Some(ask) = &state.view.pending_approval {
        // The answers are the last row inside the last frame.
        let at = total.saturating_sub(2);
        if at >= start && at < end {
            let y = area.y + (at - start) as u16;
            for (x, len, letter) in super::transcript_approval::answer_spans(ask.question.untrusted) {
                state.add_hit(Rect::new(area.x + 2 + x, y, len, 1), format!("answer:{letter}"));
            }
        }
    }
    (total, view, start)
}

/// Where a word was drawn. The styles put the same words in different places.
fn find_word(buf: &Buffer, area: Rect, word: &str) -> Option<Rect> {
    let letters: Vec<char> = word.chars().collect();
    let shows = |x: u16, y: u16| {
        letters.iter().zip(x..).all(|(letter, x)| {
            let cell = buf.cell((x, y)).and_then(|cell| cell.symbol().chars().next());
            cell == Some(*letter)
        })
    };
    let last = area.right().saturating_sub(letters.len() as u16);
    (area.y..area.bottom())
        .flat_map(|y| (area.x..=last).rev().map(move |x| (x, y)))
        .find(|(x, y)| shows(*x, *y))
        .map(|(x, y)| Rect::new(x, y, letters.len() as u16, 1))
}

/// Where a block goes: its row in the whole transcript, and the rows in sight.
#[derive(Clone, Copy)]
struct Place {
    area: Rect,
    row: usize,
    start: usize,
    end: usize,
}

fn draw_block(buf: &mut Buffer, block: &Block, place: Place, ctx: &RenderCtx, pal: Palette) {
    let Place { area, row, start, end } = place;
    let in_sight = row >= start && row < end;
    let y = || area.y + (row - start) as u16;
    match block {
        Block::Line(line) if in_sight => draw_plain_line(buf, area, y(), line, pal),
        Block::Rule(rule) if in_sight => draw_rule(buf, area, y(), rule, pal),
        Block::Line(_) | Block::Rule(_) => {}
        Block::Frame(frame) => {
            let y = i32::from(area.y) + (row as i32 - start as i32);
            let spec = FrameSpec {
                edge: frame.edge,
                fill: frame.fill,
                title: &frame.title,
                right: &frame.right,
                rows: &frame.rows,
                sweep: frame.sweep,
            };
            let mut frame_ctx = FrameCtx {
                buf,
                pal,
                tick_ms: ctx.tick_ms,
                motion: ctx.motion,
                clip: area,
            };
            draw_frame(&mut frame_ctx, area.x, y, area.width, &spec);
        }
    }
}

fn draw_rule(buf: &mut Buffer, area: Rect, y: u16, rule: &RuleLine, pal: Palette) {
    let left_len = rule.left.iter().map(|(t, _)| t.chars().count()).sum::<usize>();
    let right_len = rule.right.iter().map(|(t, _)| t.chars().count()).sum::<usize>();
    let reserved =
        if rule.left.is_empty() { 0 } else { left_len + 4 } + if rule.right.is_empty() { 0 } else { right_len + 4 };
    let n = usize::from(area.width).saturating_sub(reserved);
    let mut cx = area.x;
    if !rule.left.is_empty() {
        cx = put_str(buf, cx, y, area.width, "── ", pal.rule());
        cx = put_segs(buf, cx, y, area.width, &rule.left);
        cx = put_str(buf, cx, y, area.width, " ", pal.rule());
    }
    let rule_style = pal.rule();
    cx = put_str(buf, cx, y, area.width, &"─".repeat(n), rule_style);
    if !rule.right.is_empty() {
        cx = put_str(buf, cx, y, area.width, " ", rule_style);
        cx = put_segs(buf, cx, y, area.width, &rule.right);
        let _ = put_str(buf, cx, y, area.width, " ──", rule_style);
    }
}

fn draw_plain_line(buf: &mut Buffer, area: Rect, y: u16, line: &Line, pal: Palette) {
    let tinted = line.bg.filter(|_| pal.look != Look::Term16);
    let pad = line.pad.min(area.width / 2);
    let width = area.width.saturating_sub(pad * 2);
    put_segs_on(buf, area.x + pad, y, width, &line.segs, None, pal.bg);
    if let Some(color) = tinted {
        let from = line.from.min(area.width);
        tint_rect(
            buf,
            Rect::new(area.x + from, y, area.width.saturating_sub(from), 1),
            color,
        );
    }
}

fn render_item(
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
        TranscriptItem::Notice { mark, text } => {
            let mut segs = vec![match mark {
                Mark::Note => ("· ".to_owned(), pal.line()),
                Mark::Back => ("↺ ".to_owned(), pal.warn()),
                Mark::Switch => ("⇄ ".to_owned(), pal.vio()),
            }];
            segs.extend(inline(text, pal.soft(), pal));
            blocks.push(plain(segs));
        }
        TranscriptItem::Error { message, retryable } => {
            super::transcript_approval::render_error(blocks, message, *retryable, pal);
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
    let card = |segs: Segs| {
        Block::Line(Line {
            segs,
            bg: Some(pal.s2),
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
        edge: pal.warn,
        fill: Some(pal.tint(Hue::Warn)),
        title: vec![("steer".to_owned(), pal.warn().add_modifier(Modifier::BOLD))],
        right: Vec::new(),
        rows: wrapped.lines.into_iter().map(row).collect(),
        sweep: None,
    }));
}

fn render_reply(blocks: &mut Vec<Block>, at: &str, text: &str, ctx: &RenderCtx, pal: Palette) {
    let badge = (" builder ".to_owned(), pal.acc().bg(pal.tint(Hue::Acc)));
    let head = lr(
        vec![
            ("● ".to_owned(), pal.acc()),
            ("solo".to_owned(), pal.ink_bold()),
            ("  ".to_owned(), pal.text()),
            badge,
        ],
        right_time(at, ctx.timestamps),
        pal.line(),
        ctx.w,
        pal,
    );
    blocks.push(plain(head));
    blocks.extend(markdown::draw(text, ctx.w, pal));
}
