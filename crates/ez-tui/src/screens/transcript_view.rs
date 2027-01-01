//! Styled transcript item rendering matching `brand/tui/src/transcript.js`.

use std::rc::Rc;

use ez_protocol::TranscriptMode;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Block, FrameCtx, FrameSpec, draw_card, draw_frame, plain, soften_end};
use crate::screens::drawn::Frame;
use crate::screens::find;
use crate::screens::transcript_group;
use crate::screens::transcript_items::{RenderCtx, render_item};
use crate::screens::transcript_plan::{self, Spot};
use crate::store::glide::{Glide, Way};
use crate::store::{AppState, Find, TranscriptItem};
use crate::styles::DrawCtx;
use crate::styles::tokens;
use crate::theme::Palette;

/// The most bytes of a reply that wait to be written out.
const BEHIND: f32 = 400.0;
/// The last letters of a reply that comes in are still faint.
const SOFT: usize = 10;

/// Renders transcript items bottom-up inside `area`, returning `(total_lines, view_rows, start_offset)`.
pub fn draw_transcript(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) -> (usize, usize, usize) {
    let ctx = RenderCtx {
        w: usize::from(area.width).max(1),
        timestamps: state.timestamps,
        tick_ms: state.tick_ms,
        motion: state.motion,
    };
    let coming = coming_in(state);
    // Each section is an item with the gap under it; only the ones in sight are drawn below.
    let mut sections: Vec<(Rc<Vec<Block>>, usize)> = Vec::new();
    let mut section_hits: Vec<(usize, usize, String)> = Vec::new();
    let mut whole_hits: Vec<(usize, String)> = Vec::new();
    let mut spots: Vec<(usize, Spot)> = Vec::new();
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
            transcript: state.transcript,
            verbose: state.is_verbose(),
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
        let compact_tools = state.transcript == TranscriptMode::Compact && !state.is_verbose();
        let total_items = state.view.transcript.len();
        let mut prev_kind: Option<u8> = None;
        let mut idx = 0usize;
        while idx < total_items {
            if compact_tools && matches!(state.view.transcript[idx], TranscriptItem::Tool { .. }) {
                let start_idx = idx;
                while idx < total_items && matches!(state.view.transcript[idx], TranscriptItem::Tool { .. }) {
                    idx += 1;
                }
                let group_items: Vec<&TranscriptItem> = state.view.transcript[start_idx..idx].iter().collect();
                let key = match group_items.first() {
                    Some(TranscriptItem::Tool { call_id, .. }) => call_id.clone(),
                    _ => format!("{start_idx}"),
                };
                let expanded = state.view.open_groups.contains(&key);
                if prev_kind.is_some_and(|k| k != 1 && k != 2) {
                    sections.push((Rc::new(vec![plain(Vec::new())]), 1));
                }
                let header_blocks = transcript_group::summary_row(
                    &group_items,
                    expanded,
                    state.view.pending_approval.is_some(),
                    ctx.w,
                    &draw_ctx,
                );
                let header_h = header_blocks.iter().map(Block::height).sum();
                let header_section = sections.len();
                whole_hits.push((header_section, format!("group:{key}")));
                sections.push((Rc::new(header_blocks), header_h));
                if expanded {
                    for tool_idx in start_idx..idx {
                        let tool = &state.view.transcript[tool_idx];
                        let section = sections.len();
                        let item_drawn = drawn.get(tool_idx, tool, false, || {
                            let mut blocks = Vec::new();
                            render_item(&mut blocks, tool, state, &ctx, pal, &draw_ctx);
                            blocks
                        });
                        if let TranscriptItem::Tool {
                            name,
                            arg,
                            failed: false,
                            ..
                        } = tool
                            && matches!(name.as_str(), "edit" | "write")
                        {
                            whole_hits.push((section, format!("files:open:{arg}")));
                        } else if matches!(tool, TranscriptItem::Tool { output: Some(_), .. }) {
                            whole_hits.push((section, format!("tool:{tool_idx}")));
                        }
                        sections.push((item_drawn.blocks, item_drawn.height));
                    }
                }
                prev_kind = Some(2);
                continue;
            }
            let item = &state.view.transcript[idx];
            let is_last = idx + 1 == total_items;
            let item = coming.as_ref().filter(|_| is_last).map_or(item, |(shown, _)| shown);
            let item_drawn = drawn.get(idx, item, last_end == Some(idx), || {
                let mut blocks = Vec::new();
                render_item(&mut blocks, item, state, &ctx, pal, &draw_ctx);
                blocks
            });
            if item_drawn.blocks.is_empty() {
                idx += 1;
                continue;
            }
            let kind = match item {
                TranscriptItem::Thinking { .. } => 1,
                TranscriptItem::Tool { .. } => 2,
                _ => 3,
            };
            let tight = matches!((prev_kind, kind), (Some(1 | 2), 2));
            if prev_kind.is_some() && !tight {
                sections.push((Rc::new(vec![plain(Vec::new())]), 1));
            }
            let section = sections.len();
            match item {
                TranscriptItem::Thinking { .. } => {
                    section_hits.push((section, 0, format!("think:{idx}")));
                }
                TranscriptItem::Reply { .. } => {
                    let blocks = item_drawn.blocks.iter().enumerate();
                    let frames = blocks.filter(|(_, block)| matches!(block, Block::Frame(_) | Block::Card(_)));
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
                TranscriptItem::Plan { .. } => {
                    let found = transcript_plan::spots(item, ctx.w, pal);
                    spots.extend(found.into_iter().map(|spot| (section, spot)));
                }
                TranscriptItem::Error { retryable: true, .. } if item_drawn.height >= 2 => {
                    let down = item_drawn.height - 2;
                    for (x, len, letter) in super::transcript_approval::retry_spans() {
                        spots.push((
                            section,
                            (down, usize::from(x) + 2, usize::from(len), format!("answer:{letter}")),
                        ));
                    }
                }
                TranscriptItem::Tool { output: Some(_), .. } => whole_hits.push((section, format!("tool:{idx}"))),
                TranscriptItem::TurnEnd { .. } if last_end == Some(idx) => acts = Some(section),
                _ => {}
            }
            sections.push((item_drawn.blocks, item_drawn.height));
            prev_kind = Some(kind);
            idx += 1;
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
    let mut find = state.find.take();
    let found = find.as_ref().map_or_else(Vec::new, |find| {
        find::matching_rows(&sections, usize::from(area.width), &find.query)
    });
    if let Some(find) = &mut find {
        go_to_match(state, find, &found, max_off, view);
    }
    state.view.scroll = state.view.scroll.min(max_off);
    let off = state.view.scroll;
    let way = Way::line(max_off.saturating_sub(off), view);
    let start = state.glides.to(Glide::Conversation, way).round() as usize;
    let end = start.saturating_add(view);
    let mut row = 0usize;
    for (index, (blocks, height)) in sections.iter().enumerate() {
        if row + height <= start || row >= end {
            row += height;
            continue;
        }
        let section_row = row;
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
        for (_, (down, x, length, target)) in spots.iter().filter(|(section, _)| *section == index) {
            let at = section_row + down;
            if at >= start && at < end {
                let y = area.y + (at - start) as u16;
                state.add_hit(Rect::new(area.x + *x as u16, y, *length as u16, 1), target.clone());
            }
        }
        if acts == Some(index) {
            for word in ["copy", "retry", "fork"] {
                if let Some(spot) = find_word(buf, place, word) {
                    state.add_hit(spot, format!("turn:{word}"));
                }
            }
        }
    }
    if let Some((_, letters)) = coming {
        // What is being written is the last thing over the line that says what goes on.
        let last = total - sections.last().map_or(0, |(_, height)| *height);
        if last > start && last <= end {
            let row = Rect::new(area.x, area.y + (last - 1 - start) as u16, area.width, 1);
            soften_end(buf, row, letters.min(SOFT), pal);
        }
    }
    if let Some(find) = &find {
        find::light(buf, area, start, &found, find, pal);
    }
    state.find = find;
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

/// The reply that comes in, as far as it is written out by now, and how many bytes of it are still to come.
fn coming_in(state: &mut AppState) -> Option<(TranscriptItem, usize)> {
    let Some(TranscriptItem::Reply { at, text }) = state.view.transcript.last() else {
        return None;
    };
    if !state.view.turn_active {
        return None;
    }
    let way = Way {
        from: 0.0,
        to: text.len() as f32,
        most: BEHIND,
    };
    let end = text.floor_char_boundary(state.glides.to(Glide::Reply, way) as usize);
    let shown = TranscriptItem::Reply {
        at: at.clone(),
        text: text.get(..end)?.to_owned(),
    };
    (end < text.len()).then(|| (shown, text.len() - end))
}

/// Picks the match nearest to what was in sight, and brings the picked one into sight.
fn go_to_match(state: &mut AppState, find: &mut Find, found: &[usize], max_off: usize, view: usize) {
    find.count = found.len();
    if found.is_empty() {
        find.at = None;
        return;
    }
    let end = max_off.saturating_sub(state.view.scroll) + view;
    let nearest = found.partition_point(|row| *row < end).saturating_sub(1);
    let at = find.at.unwrap_or(nearest).min(found.len() - 1);
    find.at = Some(at);
    if std::mem::take(&mut find.follow) {
        let top = found[at].saturating_sub(view / 3);
        state.view.scroll = max_off.saturating_sub(top);
    }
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
        Block::Line(line) if in_sight => transcript_group::draw_plain_line(buf, area, y(), line, pal),
        Block::Rule(rule) if in_sight => transcript_group::draw_rule(buf, area, y(), rule, pal),
        Block::Line(_) | Block::Rule(_) => {}
        Block::Frame(frame) | Block::Card(frame) => {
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
            if matches!(block, Block::Card(_)) {
                draw_card(&mut frame_ctx, area.x, y, area.width, &spec);
            } else {
                draw_frame(&mut frame_ctx, area.x, y, area.width, &spec);
            }
        }
    }
}
