//! Tables, drawn as columns. When they do not fit, the widest columns wrap.

use ratatui::style::{Modifier, Style};

use crate::kit::{Segs, seg_len, wrap_segs};
use crate::markdown::inline;
use crate::theme::Palette;

const GAP: usize = 3;
const LEAST: usize = 6;

/// The lines of a table no wider than `width`.
pub(super) fn draw(head: &[String], rows: &[Vec<String>], width: usize, pal: Palette) -> Vec<Segs> {
    let style = |text: &String, base: Style| inline(text, base, pal);
    let bold = pal.ink().add_modifier(Modifier::BOLD);
    let head: Vec<Segs> = head.iter().map(|cell| style(cell, bold)).collect();
    let rows: Vec<Vec<Segs>> = rows
        .iter()
        .map(|row| row.iter().map(|cell| style(cell, pal.text())).collect())
        .collect();
    let widths = widths(&head, &rows, width);
    let mut out = line(&head, &widths, pal);
    let rule: Vec<String> = widths.iter().map(|width| "─".repeat(*width)).collect();
    out.push(vec![(rule.join(&"─".repeat(GAP)), pal.rule())]);
    for row in &rows {
        out.extend(line(row, &widths, pal));
    }
    out
}

fn widths(head: &[Segs], rows: &[Vec<Segs>], width: usize) -> Vec<usize> {
    let mut widths: Vec<usize> = head.iter().map(|cell| seg_len(cell).max(1)).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(seg_len(cell));
        }
    }
    let room = width.saturating_sub(GAP * widths.len().saturating_sub(1));
    while widths.iter().sum::<usize>() > room {
        let Some(widest) = widths.iter_mut().max().filter(|widest| **widest > LEAST) else {
            break;
        };
        *widest -= 1;
    }
    widths
}

fn line(cells: &[Segs], widths: &[usize], pal: Palette) -> Vec<Segs> {
    let wrapped: Vec<Vec<Segs>> = cells
        .iter()
        .zip(widths)
        .map(|(cell, width)| wrap_segs(cell, *width, 0, pal))
        .collect();
    let height = wrapped.iter().map(Vec::len).max().unwrap_or(0).max(1);
    (0..height)
        .map(|row| {
            let mut out: Segs = Vec::new();
            for (index, (cell, width)) in wrapped.iter().zip(widths).enumerate() {
                let part = cell.get(row).cloned().unwrap_or_default();
                let gap = if index + 1 < widths.len() { GAP } else { 0 };
                let fill = width.saturating_sub(seg_len(&part)) + gap;
                out.extend(part);
                out.push((" ".repeat(fill), pal.text()));
            }
            out
        })
        .collect()
}
