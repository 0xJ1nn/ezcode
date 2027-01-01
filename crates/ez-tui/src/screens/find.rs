//! Finds text in the drawn transcript and lights it.

use std::rc::Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{Block, clip, put_segs, seg_len};
use crate::prompt::wrap::graphemes;
use crate::store::Find;
use crate::theme::Palette;

/// The rows, counted from the top of the transcript, that hold the text; one entry per match.
pub(super) fn matching_rows(sections: &[(Rc<Vec<Block>>, usize)], width: usize, query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }
    let mut row = 0;
    for (blocks, _) in sections {
        for block in blocks.iter() {
            for line in lines(block, width) {
                let count = line.to_lowercase().matches(&query).count();
                found.extend(std::iter::repeat_n(row, count));
                row += 1;
            }
        }
    }
    found
}

fn lines(block: &Block, width: usize) -> Vec<String> {
    let text = |segs: &[(String, Style)], max_cells: usize| {
        let joined: String = segs.iter().map(|(text, _)| text.as_str()).collect();
        truncate_cells(&joined, max_cells)
    };
    let width_u16 = u16::try_from(width).unwrap_or(u16::MAX);
    match block {
        Block::Line(line) => {
            let pad = usize::from(line.pad.min(width_u16 / 2));
            vec![text(&line.segs, width.saturating_sub(pad * 2))]
        }
        Block::Rule(rule) => vec![truncate_cells(
            &format!("{} {}", text(&rule.left, width), text(&rule.right, width)),
            width,
        )],
        Block::Frame(frame) => {
            let inner = width.saturating_sub(4);
            let title = truncate_cells(
                &format!("{} {}", text(&frame.title, inner), text(&frame.right, inner)),
                inner,
            );
            let rows = frame.rows.iter().map(|row| text(&row.segs, inner));
            std::iter::once(title).chain(rows).chain([String::new()]).collect()
        }
        Block::Card(card) => {
            let inner = width.saturating_sub(4);
            let title = truncate_cells(
                &format!("{} {}", text(&card.title, inner), text(&card.right, inner)),
                inner,
            );
            let rows = card.rows.iter().map(|row| text(&row.segs, inner));
            std::iter::once(title).chain(rows).collect()
        }
    }
}

fn truncate_cells(text: &str, max_cells: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for (glyph, w) in graphemes(text) {
        if used + w > max_cells {
            break;
        }
        out.push_str(glyph);
        used += w;
    }
    out
}

/// Lights every match in sight, the current one brighter. `rows` is what [`matching_rows`] found and
/// `start` the first row in sight.
pub(super) fn light(buf: &mut Buffer, area: Rect, start: usize, rows: &[usize], find: &Find, pal: Palette) {
    let query: Vec<char> = find.query.to_lowercase().chars().collect();
    for (y, row) in (area.y..area.bottom()).zip(start..) {
        let first = rows.partition_point(|at| *at < row);
        let mut nth = first;
        let mut x = area.x;
        while nth < rows.len() && rows[nth] == row && x + query.len() as u16 <= area.right() {
            if !holds(buf, x, y, &query) {
                x += 1;
                continue;
            }
            let look = if find.at == Some(nth) {
                pal.acc_rev()
            } else {
                pal.ink_rev()
            };
            for cell_x in x..x + query.len() as u16 {
                if let Some(cell) = buf.cell_mut((cell_x, y)) {
                    cell.set_style(look.add_modifier(Modifier::BOLD));
                }
            }
            x += query.len() as u16;
            nth += 1;
        }
    }
}

fn holds(buf: &Buffer, x: u16, y: u16, query: &[char]) -> bool {
    query.iter().zip(x..).all(|(letter, x)| {
        let cell = buf.cell((x, y)).and_then(|cell| cell.symbol().chars().next());
        cell.is_some_and(|ch| ch.to_lowercase().eq([*letter]))
    })
}

/// The box the text is written in, with the count and the keys.
pub(super) fn draw_box(buf: &mut Buffer, area: Rect, find: &Find, pal: Palette) {
    let mut status = Vec::new();
    if find.count > 0 {
        let at = find.at.map_or(1, |at| at + 1);
        status.push((format!("{at} of {}", find.count), pal.ink()));
        status.push(("  ⏎ next  ⇧⏎ back  esc".to_owned(), pal.dim()));
    } else if !find.query.is_empty() {
        status.push(("no matches".to_owned(), pal.dim()));
    }
    let head = [("find ".to_owned(), pal.dim()), ("▕ ".to_owned(), pal.line())];
    let tail = [("▌".to_owned(), pal.acc()), (" ▏  ".to_owned(), pal.line())];
    let room = usize::from(area.width).saturating_sub(seg_len(&head) + seg_len(&tail) + seg_len(&status));
    let mut segs = head.to_vec();
    segs.push((clip(&find.query, room), pal.ink_bold()));
    segs.extend(tail);
    segs.extend(status);
    put_segs(buf, area.x, area.y, area.width, &segs);
}
