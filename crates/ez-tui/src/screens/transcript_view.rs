//! Styled transcript item rendering matching `brand/tui/src/transcript.js`.

use ez_core::{Look, Motion};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::kit::{FrameCtx, FrameRow, FrameSpec, draw_frame, fill, put_segs_on};
use crate::screens::header::spin_glyph;
use crate::screens::transcript_markdown::{MdBlock, code_line, inline_segs, parse_markdown, wrap_segs};
use crate::store::{AppState, TranscriptItem};
use crate::theme::{Hue, Palette};

pub(super) type Segs = Vec<(String, Style)>;

pub(super) struct Line {
    segs: Segs,
    bg: Option<Color>,
    pad: u16,
}

pub(super) struct FrameBlock {
    pub(super) edge: Color,
    pub(super) fill: Option<Color>,
    pub(super) title: Segs,
    pub(super) right: Segs,
    pub(super) rows: Vec<FrameRow>,
    pub(super) sweep: Option<Color>,
}

pub(super) enum Block {
    Line(Line),
    Frame(FrameBlock),
}

impl Block {
    fn height(&self) -> usize {
        match self {
            Block::Line(_) => 1,
            Block::Frame(frame) => frame.rows.len() + 2,
        }
    }
}

pub(super) struct RenderCtx<'a> {
    pub(super) w: usize,
    pub(super) timestamps: bool,
    pub(super) spin: &'a str,
    pub(super) tick_ms: u64,
    pub(super) motion: Motion,
}

/// Renders transcript items bottom-up inside `area`, returning `(total_lines, view_rows, start_offset)`.
pub fn draw_transcript(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) -> (usize, usize, usize) {
    let spin = spin_glyph(state);
    let ctx = RenderCtx {
        w: usize::from(area.width).max(1),
        timestamps: state.timestamps,
        spin: &spin,
        tick_ms: state.tick_ms,
        motion: state.motion,
    };
    let mut blocks: Vec<Block> = Vec::new();
    for (idx, item) in state.transcript.iter().enumerate() {
        if idx > 0 {
            blocks.push(plain(Vec::new()));
        }
        render_item(&mut blocks, item, &ctx, pal);
    }
    if let Some(ask) = &state.pending_approval {
        if !blocks.is_empty() {
            blocks.push(plain(Vec::new()));
        }
        render_approval(&mut blocks, &ask.summary, ask.untrusted, pal);
    }
    let total: usize = blocks.iter().map(Block::height).sum();
    let view = usize::from(area.height);
    let max_off = total.saturating_sub(view);
    let off = state.scroll.min(max_off);
    let start = max_off.saturating_sub(off);
    let end = start.saturating_add(view);
    let mut row = 0usize;
    for block in &blocks {
        let height = block.height();
        match block {
            Block::Line(line) if row >= start && row < end => {
                draw_plain_line(buf, area, area.y + (row - start) as u16, line, pal);
            }
            Block::Line(_) => {}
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
        row += height;
    }
    (total, view, start)
}

fn draw_plain_line(buf: &mut Buffer, area: Rect, y: u16, line: &Line, pal: Palette) {
    let tinted = line.bg.filter(|_| pal.look != Look::Term16);
    if let Some(color) = tinted {
        fill(buf, Rect::new(area.x, y, area.width, 1), pal.text().bg(color));
    }
    if line.segs.is_empty() {
        return;
    }
    let pad = line.pad.min(area.width / 2);
    let width = area.width.saturating_sub(pad * 2);
    put_segs_on(buf, area.x + pad, y, width, &line.segs, tinted, pal.bg);
}

pub(super) fn plain(segs: Segs) -> Block {
    Block::Line(Line { segs, bg: None, pad: 0 })
}

fn render_item(blocks: &mut Vec<Block>, item: &TranscriptItem, ctx: &RenderCtx, pal: Palette) {
    match item {
        TranscriptItem::User { at, text } => render_user(blocks, at, text, ctx, pal),
        TranscriptItem::Thinking { at, text } => render_thinking(blocks, at, text, ctx, pal),
        TranscriptItem::Reply { at, text } => render_reply(blocks, at, text, ctx, pal),
        TranscriptItem::Tool {
            name,
            arg,
            output,
            failed,
            ..
        } => super::transcript_tools::render_tool(blocks, name, arg, output.as_deref(), *failed, ctx, pal),
        TranscriptItem::Notice { text } => {
            let mut segs = vec![("· ".to_owned(), pal.line())];
            segs.extend(inline_segs(text, pal.soft(), pal));
            blocks.push(plain(segs));
        }
        TranscriptItem::Error { message, retryable } => {
            render_error(blocks, message, *retryable, pal);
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
    let wrapped = wrap_segs(&[(text.to_owned(), pal.ink())], iw.saturating_sub(12).max(1), 0, pal);
    let mut rows: Vec<Segs> = Vec::new();
    for (idx, segs) in wrapped.into_iter().enumerate() {
        if idx == 0 {
            let mut line = vec![("› ".to_owned(), pal.acc_bold())];
            line.extend(segs);
            rows.push(lr(line, right_time(at, ctx.timestamps), pal.line(), iw, pal));
        } else {
            let mut line = vec![("  ".to_owned(), pal.text())];
            line.extend(segs);
            rows.push(line);
        }
    }
    let card = |segs: Segs| {
        Block::Line(Line {
            segs,
            bg: Some(pal.s2),
            pad: 2,
        })
    };
    blocks.push(card(Vec::new()));
    for segs in rows {
        blocks.push(card(segs));
    }
    blocks.push(card(Vec::new()));
}

fn render_thinking(blocks: &mut Vec<Block>, at: &str, text: &str, ctx: &RenderCtx, pal: Palette) {
    let italic = pal.vio().add_modifier(Modifier::ITALIC);
    let head = lr(
        vec![("Thinking".to_owned(), italic)],
        right_time(at, ctx.timestamps),
        pal.line(),
        ctx.w,
        pal,
    );
    blocks.push(plain(head));
    for line in wrap_segs(&[(text.to_owned(), italic)], ctx.w.saturating_sub(2), 2, pal) {
        blocks.push(plain(line));
    }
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
    let md = parse_markdown(text);
    let mut prev_item = false;
    for (idx, block) in md.iter().enumerate() {
        let is_item = matches!(block, MdBlock::Item(_));
        if idx > 0 && !(prev_item && is_item) {
            blocks.push(plain(Vec::new()));
        }
        render_md_block(blocks, block, ctx, pal);
        prev_item = is_item;
    }
}

fn render_md_block(blocks: &mut Vec<Block>, block: &MdBlock, ctx: &RenderCtx, pal: Palette) {
    match block {
        MdBlock::Paragraph(text) => {
            let segs = inline_segs(text, pal.text(), pal);
            for line in wrap_segs(&segs, ctx.w, 0, pal) {
                blocks.push(plain(line));
            }
        }
        MdBlock::Item(text) => {
            let segs = inline_segs(text, pal.text(), pal);
            for (idx, mut line) in wrap_segs(&segs, ctx.w.saturating_sub(2), 4, pal)
                .into_iter()
                .enumerate()
            {
                if idx == 0
                    && let Some(first) = line.first_mut()
                {
                    first.0 = "  • ".to_owned();
                    first.1 = pal.acc();
                }
                blocks.push(plain(line));
            }
        }
        MdBlock::Code { title, lines } => {
            let rows = lines
                .iter()
                .enumerate()
                .map(|(n, code)| FrameRow {
                    segs: code_line(code, n + 1, pal),
                    bg: None,
                })
                .collect();
            blocks.push(Block::Frame(FrameBlock {
                edge: pal.rule,
                fill: Some(pal.s1),
                title: vec![(title.clone(), pal.cyan())],
                right: vec![("copy".to_owned(), pal.dim().add_modifier(Modifier::UNDERLINED))],
                rows,
                sweep: None,
            }));
        }
    }
}

fn render_error(blocks: &mut Vec<Block>, message: &str, retryable: bool, pal: Palette) {
    let title = vec![("✗ ".to_owned(), pal.err()), ("error".to_owned(), pal.ink_bold())];
    let mut rows = vec![FrameRow {
        segs: vec![(message.to_owned(), pal.soft())],
        bg: None,
    }];
    if retryable {
        rows.push(FrameRow {
            segs: Vec::new(),
            bg: None,
        });
        rows.push(FrameRow {
            segs: retry_chips(pal),
            bg: None,
        });
    }
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.err,
        fill: Some(pal.faint(Hue::Err)),
        title,
        right: Vec::new(),
        rows,
        sweep: None,
    }));
}

fn retry_chips(pal: Palette) -> Segs {
    vec![
        (" r retry now ".to_owned(), pal.acc_rev().add_modifier(Modifier::BOLD)),
        (" ".to_owned(), pal.text()),
        (" m ".to_owned(), pal.ink().bg(pal.s3)),
        (" ".to_owned(), pal.text()),
        ("switch model".to_owned(), pal.dim()),
        (" ".to_owned(), pal.text()),
    ]
}

fn render_approval(blocks: &mut Vec<Block>, summary: &str, untrusted: bool, pal: Palette) {
    let title = vec![
        ("● ".to_owned(), pal.acc()),
        ("solo".to_owned(), pal.ink_bold()),
        ("  ".to_owned(), pal.text()),
        (" builder ".to_owned(), pal.acc().bg(pal.tint(Hue::Acc))),
        ("  needs you".to_owned(), pal.acc_bold()),
    ];
    let right = vec![("waiting 0:00".to_owned(), pal.acc())];
    let mut rows = vec![FrameRow {
        segs: vec![
            ("wants to run ".to_owned(), pal.soft()),
            (format!(" {summary} "), pal.ink_bold().bg(pal.s3)),
        ],
        bg: None,
    }];
    if untrusted {
        rows.push(FrameRow {
            segs: vec![("untrusted content · always asks".to_owned(), pal.dim())],
            bg: None,
        });
    }
    rows.push(FrameRow {
        segs: Vec::new(),
        bg: None,
    });
    rows.push(FrameRow {
        segs: approval_chips(untrusted, pal),
        bg: None,
    });
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.acc,
        fill: Some(pal.tint(Hue::Acc)),
        title,
        right,
        rows,
        sweep: None,
    }));
}

fn approval_chips(untrusted: bool, pal: Palette) -> Segs {
    let mut out = vec![
        (" y allow once ".to_owned(), pal.acc_rev().add_modifier(Modifier::BOLD)),
        (" ".to_owned(), pal.text()),
    ];
    if !untrusted {
        out.push((" a ".to_owned(), pal.ink().bg(pal.s3)));
        out.push((" ".to_owned(), pal.text()));
        out.push(("always".to_owned(), pal.dim()));
        out.push((" ".to_owned(), pal.text()));
    }
    out.push((" n ".to_owned(), pal.ink().bg(pal.s3)));
    out.push((" ".to_owned(), pal.text()));
    out.push(("no".to_owned(), pal.dim()));
    out.push((" ".to_owned(), pal.text()));
    out.push((" d ".to_owned(), pal.ink().bg(pal.s3)));
    out.push((" ".to_owned(), pal.text()));
    out.push(("details".to_owned(), pal.dim()));
    out.push((" ".to_owned(), pal.text()));
    out
}
