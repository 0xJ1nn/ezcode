//! Changes: every file the session changed under each other, in one scroll.

use ez_protocol::{FileDiff, FileKind, Look};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{Segs, fill, put_segs, squares};
use crate::screens::diff_rows_view::{ScreenRow, lay_out};
use crate::screens::sheet::{Item, Sheet, draw_bar, draw_items, list_top, put_item};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// The least width with room for two columns.
const TWO_COLUMNS: u16 = 80;

/// What the lines were made for. They are made again only when one of these is another.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Made {
    session: String,
    version: u64,
    width: u16,
    split: bool,
    look: Look,
}

/// Every line of the page, kept between frames.
pub(crate) struct Laid {
    made: Made,
    lines: Vec<Line>,
    /// The line each file starts on.
    files: Vec<usize>,
    /// The lines a hunk starts on.
    hunks: Vec<usize>,
    /// Rows on screen in the last frame.
    view: usize,
}

enum Line {
    Gap,
    File(usize),
    Code(ScreenRow),
}

impl Laid {
    fn new(made: Made, entries: &[FileDiff], pal: Palette) -> Self {
        let mut laid = Self {
            made,
            lines: Vec::new(),
            files: Vec::new(),
            hunks: Vec::new(),
            view: 1,
        };
        for (index, entry) in entries.iter().enumerate() {
            if index > 0 {
                laid.lines.push(Line::Gap);
            }
            laid.files.push(laid.lines.len());
            laid.lines.push(Line::File(index));
            for row in lay_out(&entry.diff, usize::from(laid.made.width), laid.made.split, pal) {
                if row.hunk {
                    laid.hunks.push(laid.lines.len());
                }
                laid.lines.push(Line::Code(row));
            }
        }
        laid
    }

    /// The file a line belongs to.
    fn file_at(&self, line: usize) -> usize {
        self.files.partition_point(|start| *start <= line).saturating_sub(1)
    }

    fn last_top(&self) -> usize {
        self.lines.len().saturating_sub(self.view)
    }
}

impl AppState {
    /// The first line on screen, over all files.
    fn changes_top(&self, laid: &Laid) -> usize {
        let start = laid.files.get(self.view.changes.open).copied().unwrap_or(0);
        (start + self.view.changes.top).min(laid.last_top())
    }

    /// Scrolls by lines, through one file into the next.
    pub(crate) fn scroll_changes(&mut self, lines: isize) {
        let Some(laid) = &self.changes_laid else {
            return;
        };
        let line = self.changes_top(laid).saturating_add_signed(lines).min(laid.last_top());
        let file = laid.file_at(line);
        self.view.changes.top = line - laid.files.get(file).copied().unwrap_or(0);
        self.view.changes.open = file;
    }

    /// Goes on to the next hunk, or back to the one before.
    pub(crate) fn jump_hunk(&mut self, down: bool) {
        let Some(laid) = &self.changes_laid else {
            return;
        };
        let top = self.changes_top(laid);
        // The name of the file stays on the first row, so a hunk is read from the second on.
        let next = if down {
            laid.hunks.iter().find(|at| **at > top + 1)
        } else {
            laid.hunks.iter().rev().find(|at| **at < top + 1)
        };
        if let Some(next) = next {
            let by = next.saturating_sub(1) as isize - top as isize;
            self.scroll_changes(by);
        }
    }
}

/// Draws the page over the session.
pub fn draw_diff(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let changes = &state.view.changes;
    let (count, done) = (changes.files.len(), changes.approved.len());
    let approve = match changes.current() {
        Some(entry) if changes.approved.contains(&entry.file.path) => "take back approval",
        _ => "approve file",
    };
    let columns = if state.split_diff { "one column" } else { "two columns" };
    let note = if count == 0 {
        String::new()
    } else {
        format!("{done} of {count} approved")
    };
    let mut keys = vec![
        ("a", approve, "diff:approve"),
        ("b", "send back", "diff:back"),
        ("tab", "next file", "diff:next"),
        ("j/k", "change", ""),
    ];
    if area.width >= TWO_COLUMNS {
        keys.push(("s", columns, "diff:split"));
    }
    let sheet = Sheet {
        title: "changes",
        hue: Hue::Warn,
        width: 140,
        ask: None,
        note: &note,
        keys: &keys,
    };
    if count == 0 {
        let words = "No changes yet. Edits show here as they happen.";
        let items = [Item::Text(vec![(words.to_owned(), pal.dim())], Segs::new())];
        let list = sheet.open(buf, area, 1, state, pal);
        draw_items(buf, list, &items, state, pal);
        return;
    }
    let width = area.width.min(sheet.width).saturating_sub(8);
    let made = Made {
        session: state.view.id.clone(),
        version: state.view.changes.version,
        width,
        split: state.split_diff && area.width >= TWO_COLUMNS,
        look: pal.look,
    };
    let kept = state.changes_laid.take().filter(|laid| laid.made == made);
    let mut laid = kept.unwrap_or_else(|| Laid::new(made, &state.view.changes.files, pal));
    let list = sheet.open(buf, area, laid.lines.len(), state, pal);
    laid.view = usize::from(list.height).max(1);
    draw_lines(buf, list, &laid, state, pal);
    state.changes_laid = Some(laid);
}

fn draw_lines(buf: &mut Buffer, list: Rect, laid: &Laid, state: &mut AppState, pal: Palette) {
    let first = list_top(state.changes_top(laid), list, state);
    for (line, y) in laid.lines.iter().skip(first).zip(list.y..list.bottom()) {
        let row = Rect { y, height: 1, ..list };
        match line {
            Line::Gap => {}
            Line::File(index) => draw_name(buf, row, *index, state, pal),
            Line::Code(code) => draw_row(buf, row, code),
        }
    }
    if matches!(laid.lines.get(first), Some(Line::Code(_))) {
        // The name of the file stays in sight while its changes go by.
        let row = Rect { height: 1, ..list };
        fill(buf, row, pal.canvas());
        draw_name(buf, row, laid.file_at(first), state, pal);
    }
    draw_bar(buf, list, laid.lines.len(), first, pal);
}

fn draw_name(buf: &mut Buffer, row: Rect, index: usize, state: &mut AppState, pal: Palette) {
    let changes = &state.view.changes;
    let Some(entry) = changes.files.get(index) else {
        return;
    };
    let approved = changes.approved.contains(&entry.file.path);
    let mark = if approved {
        ("✓ ", pal.ok())
    } else {
        ("○ ", pal.line())
    };
    let room = usize::from(row.width).saturating_sub(40).max(12);
    let mut left = vec![
        (mark.0.to_owned(), mark.1),
        (path_end(&entry.file.path, room), pal.cyan()),
        (format!("  {}  ", counts(entry)), pal.dim()),
    ];
    left.extend(squares(entry.file.added, entry.file.removed, 5, pal));
    let right = match (entry.changed_outside, approved) {
        (true, _) => ("changed outside ez since", pal.warn()),
        (false, true) => ("approved", pal.ok()),
        (false, false) => ("", pal.dim()),
    };
    let item = Item::Row(left, vec![(right.0.to_owned(), right.1)], format!("diff:file:{index}"));
    let is_open = index == changes.open;
    put_item(buf, row, &item, is_open, state, pal);
}

fn draw_row(buf: &mut Buffer, area: Rect, row: &ScreenRow) {
    let width = match row.halves.len() {
        2 => area.width.saturating_sub(1) / 2,
        _ => area.width,
    };
    for ((segs, surface), x) in row.halves.iter().zip([area.x, area.x + width + 1]) {
        let base = surface.map(|color| Style::default().bg(color));
        if let Some(base) = base {
            fill(buf, Rect::new(x, area.y, width, 1), base);
        }
        let segs: Vec<_> = segs
            .iter()
            .map(|(text, style)| (text.as_str(), base.map_or(*style, |base| style.patch(base))))
            .collect();
        put_segs(buf, x, area.y, width, &segs);
    }
}

/// `+18 −4`, leaving out a side that is zero.
pub(super) fn counts(entry: &FileDiff) -> String {
    let file = &entry.file;
    match (file.kind, file.added, file.removed) {
        (FileKind::Deleted, ..) => "deleted".to_owned(),
        (_, added, 0) => format!("+{added}"),
        (_, 0, removed) => format!("−{removed}"),
        (_, added, removed) => format!("+{added} −{removed}"),
    }
}

/// The end of a path says more than its start.
pub(super) fn path_end(path: &str, room: usize) -> String {
    let letters: Vec<char> = path.chars().collect();
    if letters.len() <= room {
        return path.to_owned();
    }
    let tail: String = letters[letters.len() - room.saturating_sub(1)..].iter().collect();
    // Cut between two folders when one starts inside what is left.
    let tail = tail.find('/').map_or(tail.as_str(), |at| &tail[at..]);
    format!("…{tail}")
}
