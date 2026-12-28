//! Draws a parsed reply as lines and frames.

use ez_client::reading::{MdBlock, parse};
use ratatui::style::Modifier;

use crate::kit::{Block, FrameBlock, FrameRow, Segs, Wash, plain, wrap_segs};
use crate::markdown::{code_line, inline, table};
use crate::prompt::wrap::graphemes;
use crate::theme::{Hue, Palette};

/// Cells a line number takes.
const NUMBER: usize = 5;

/// The blocks of a reply `width` cells wide.
pub(crate) fn draw(text: &str, width: usize, pal: Palette) -> Vec<Block> {
    let blocks = parse(text);
    let mut out = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let after = index.checked_sub(1).map(|before| &blocks[before]);
        if after.is_some_and(|after| !stays_close(after, block)) {
            out.push(plain(Vec::new()));
        }
        draw_block(&mut out, block, width, pal);
    }
    out
}

/// Entries of a list follow each other without a gap, and so does what a heading or a line introduces.
fn stays_close(above: &MdBlock, below: &MdBlock) -> bool {
    let is_item = |block: &MdBlock| matches!(block, MdBlock::Item { .. });
    is_item(above) && is_item(below)
}

fn draw_block(out: &mut Vec<Block>, block: &MdBlock, width: usize, pal: Palette) {
    let wrap = |line: &String, base, width: usize| wrap_segs(&inline(line, base, pal), width, 0, pal);
    match block {
        MdBlock::Heading(level, text) => {
            let base = pal.ink().add_modifier(Modifier::BOLD);
            let base = if *level == 1 {
                base.add_modifier(Modifier::UNDERLINED)
            } else {
                base
            };
            out.extend(wrap(text, base, width).into_iter().map(plain));
        }
        MdBlock::Paragraph(lines) => {
            let lines = lines.iter().flat_map(|line| wrap(line, pal.text(), width));
            out.extend(lines.map(plain));
        }
        MdBlock::Item { depth, marker, lines } => {
            let indent = 2 + depth * 2;
            let hang = indent + marker.chars().count() + 1;
            let room = width.saturating_sub(hang).max(8);
            let hue = if marker == "○" { pal.line() } else { pal.acc() };
            let lines = lines.iter().flat_map(|line| wrap(line, pal.text(), room));
            for (index, line) in lines.enumerate() {
                let mut segs: Segs = if index == 0 {
                    vec![(" ".repeat(indent), pal.text()), (format!("{marker} "), hue)]
                } else {
                    vec![(" ".repeat(hang), pal.text())]
                };
                segs.extend(line);
                out.push(plain(segs));
            }
        }
        MdBlock::Quote(lines) => {
            let base = pal.soft().add_modifier(Modifier::ITALIC);
            for line in lines
                .iter()
                .flat_map(|line| wrap(line, base, width.saturating_sub(4).max(8)))
            {
                let mut segs = vec![("    ".to_owned(), pal.text())];
                segs.extend(line);
                out.push(plain(segs));
            }
        }
        MdBlock::Rule => out.push(plain(vec![("─".repeat(width), pal.rule())])),
        MdBlock::Table { head, rows } => out.extend(table::draw(head, rows, width, pal).into_iter().map(plain)),
        MdBlock::Code { title, lines } => {
            let room = width.saturating_sub(4 + NUMBER).max(8);
            let rows = lines.iter().zip(1..).flat_map(|(code, number)| {
                let mut segs = code_line(&code.replace('\t', "    "), number, pal);
                let number = segs.remove(0);
                fold(segs, room).into_iter().enumerate().map(move |(index, mut segs)| {
                    let lead = if index == 0 {
                        number.clone()
                    } else {
                        (" ".repeat(NUMBER), pal.text())
                    };
                    segs.insert(0, lead);
                    FrameRow { segs, bg: None }
                })
            });
            let name = if pal.is_lit() && !title.is_empty() {
                (
                    format!(" {title} "),
                    pal.cyan().bg(pal.tint(Hue::Cyan)).add_modifier(Modifier::BOLD),
                )
            } else {
                (title.clone(), pal.cyan())
            };
            out.push(Block::Frame(FrameBlock {
                edge: if pal.is_lit() { pal.edge(Hue::Cyan) } else { pal.rule },
                fill: Some(Wash::or((Hue::Cyan, 0.1), (Hue::Vio, 0.03), pal.s1, pal)),
                title: vec![name],
                right: vec![("copy".to_owned(), pal.dim().add_modifier(Modifier::UNDERLINED))],
                rows: rows.collect(),
                sweep: None,
            }));
        }
    }
}

/// Continues a line of code that is too long on the next row, exactly where it was cut.
fn fold(segs: Segs, width: usize) -> Vec<Segs> {
    let mut rows: Vec<Segs> = vec![Vec::new()];
    let mut used = 0;
    for (text, style) in segs {
        for (glyph, glyph_width) in graphemes(&text) {
            if used > 0 && used + glyph_width > width {
                rows.push(Vec::new());
                used = 0;
            }
            used += glyph_width;
            let Some(row) = rows.last_mut() else { continue };
            match row.last_mut() {
                Some((part, same)) if *same == style => part.push_str(glyph),
                _ => row.push((glyph.to_owned(), style)),
            }
        }
    }
    rows
}
