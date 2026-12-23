//! Lays out a diff as screen rows, in one column or in two.

use ratatui::style::{Color, Style};

use crate::kit::{DiffLine, DiffRow, Segs, diff_rows};
use crate::theme::{Hue, Palette};

/// One row on screen: up to two halves, each with its own surface.
pub(super) struct ScreenRow {
    pub halves: Vec<(Segs, Option<Color>)>,
    /// Whether a hunk starts here.
    pub hunk: bool,
}

/// Cells before the text in one column: both numbers and the sign.
const LEAD: usize = 13;
/// Cells before the text in each of two columns.
const HALF_LEAD: usize = 7;

/// Every row of a diff at this width.
pub(super) fn lay_out(diff: &str, width: usize, split: bool, pal: Palette) -> Vec<ScreenRow> {
    let rows = diff_rows(diff);
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        match &rows[at] {
            DiffRow::Hunk(header) => {
                if at > 0 {
                    out.push(blank());
                }
                out.push(hunk(header, pal));
                at += 1;
            }
            DiffRow::Line(line) if split => {
                let end = change_end(&rows, at);
                if end == at {
                    out.extend(pair(Some(line), Some(line), width, pal));
                    at += 1;
                } else {
                    let run: Vec<&DiffLine> = rows[at..end].iter().filter_map(as_line).collect();
                    let gone: Vec<&DiffLine> = run.iter().copied().filter(|line| line.sign == '-').collect();
                    let come: Vec<&DiffLine> = run.iter().copied().filter(|line| line.sign == '+').collect();
                    for index in 0..gone.len().max(come.len()) {
                        out.extend(pair(gone.get(index).copied(), come.get(index).copied(), width, pal));
                    }
                    at = end;
                }
            }
            DiffRow::Line(line) => {
                out.extend(single(line, width, pal));
                at += 1;
            }
        }
    }
    out
}

fn as_line(row: &DiffRow) -> Option<&DiffLine> {
    match row {
        DiffRow::Line(line) => Some(line),
        DiffRow::Hunk(_) => None,
    }
}

/// The end of the run of changed lines that starts at `at`; `at` itself when that line did not change.
fn change_end(rows: &[DiffRow], at: usize) -> usize {
    let changed = |row: &DiffRow| as_line(row).is_some_and(|line| line.sign != ' ');
    at + rows[at..].iter().take_while(|row| changed(row)).count()
}

fn blank() -> ScreenRow {
    ScreenRow {
        halves: Vec::new(),
        hunk: false,
    }
}

fn hunk(header: &str, pal: Palette) -> ScreenRow {
    // What follows the second @@ is the function the hunk is in.
    let (range, place) = match header[2..].find("@@") {
        Some(end) => header.split_at(end + 4),
        None => (header, ""),
    };
    ScreenRow {
        halves: vec![(vec![(range.to_owned(), pal.dim()), (place.to_owned(), pal.ink())], None)],
        hunk: true,
    }
}

struct Look {
    text: Style,
    surface: Option<Color>,
}

fn look(sign: char, pal: Palette) -> Look {
    match sign {
        '+' => Look {
            text: pal.ok(),
            surface: Some(pal.tint(Hue::Add)),
        },
        '-' => Look {
            text: pal.err(),
            surface: Some(pal.tint(Hue::Del)),
        },
        _ => Look {
            text: pal.text(),
            surface: None,
        },
    }
}

fn number(number: Option<usize>, width: usize) -> String {
    number.map_or_else(|| " ".repeat(width), |number| format!("{number:>width$}"))
}

fn sign(sign: char) -> char {
    if sign == '-' { '−' } else { sign }
}

/// The text in pieces no wider than `width`; at least one, so an empty line still takes a row.
fn pieces(text: &str, width: usize) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    let mut pieces: Vec<String> = letters.chunks(width.max(1)).map(|part| part.iter().collect()).collect();
    if pieces.is_empty() {
        pieces.push(String::new());
    }
    pieces
}

fn single(line: &DiffLine, width: usize, pal: Palette) -> Vec<ScreenRow> {
    let look = look(line.sign, pal);
    let lead = format!("{}{}", number(line.old, 4), number(line.new, 5));
    pieces(&line.text, width.saturating_sub(LEAD))
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let (lead, sign) = if index == 0 {
                (lead.clone(), sign(line.sign))
            } else {
                (" ".repeat(9), ' ')
            };
            let segs = vec![(lead, pal.line()), (format!("  {sign} "), look.text), (text, look.text)];
            ScreenRow {
                halves: vec![(segs, look.surface)],
                hunk: false,
            }
        })
        .collect()
}

fn pair(left: Option<&DiffLine>, right: Option<&DiffLine>, width: usize, pal: Palette) -> Vec<ScreenRow> {
    let half = width.saturating_sub(1) / 2;
    let side = |line: Option<&DiffLine>, old: bool| -> Vec<(Segs, Option<Color>)> {
        let Some(line) = line else {
            return Vec::new();
        };
        let look = look(line.sign, pal);
        let place = number(if old { line.old } else { line.new }, 4);
        let part = |(index, text): (usize, String)| {
            let (place, sign) = if index == 0 {
                (place.clone(), sign(line.sign))
            } else {
                (" ".repeat(4), ' ')
            };
            let segs = vec![(place, pal.line()), (format!(" {sign} "), look.text), (text, look.text)];
            (segs, look.surface)
        };
        pieces(&line.text, half.saturating_sub(HALF_LEAD))
            .into_iter()
            .enumerate()
            .map(part)
            .collect()
    };
    let (mut left, mut right) = (side(left, true).into_iter(), side(right, false).into_iter());
    let mut out = Vec::new();
    loop {
        let (one, two) = (left.next(), right.next());
        if one.is_none() && two.is_none() {
            return out;
        }
        out.push(ScreenRow {
            halves: vec![one.unwrap_or_default(), two.unwrap_or_default()],
            hunk: false,
        });
    }
}
