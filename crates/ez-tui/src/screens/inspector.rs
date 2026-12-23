//! The right panel: what is happening now. The numbers of the session are in the bar under the prompt.

use ez_protocol::{FileKind, MemberState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{Depth, Pane, Segs, clip, lr, put_segs, spin_glyph};
use crate::screens::diff::path_end;
use crate::store::{AppState, TodoStatus, TranscriptItem};
use crate::theme::{Hue, Palette};

/// Draws the panes from the top while they fit.
pub(super) fn draw(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let mut area = area;
    for pane in [draw_now, draw_todo, draw_files] {
        let taken = pane(buf, area, state, pal);
        area = Rect::new(area.x, area.y + taken, area.width, area.height - taken);
    }
}

/// The model's own list of steps. Returns the rows it took.
fn draw_todo(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) -> u16 {
    let steps = &state.view.todo;
    if steps.is_empty() || area.height < 3 {
        return 0;
    }
    let done = steps.iter().filter(|step| step.status == TodoStatus::Done).count();
    let count = format!("{done} of {}", steps.len());
    let room = usize::from(area.height - 2).min(steps.len());
    // A list that does not fit shows the part the work is in.
    let at = steps
        .iter()
        .position(|step| step.status != TodoStatus::Done)
        .unwrap_or(steps.len());
    let first = at.saturating_sub(room / 2).min(steps.len() - room);
    let pane = Rect::new(area.x, area.y, area.width, room as u16 + 2);
    let inner = Pane::new(Hue::Vio, &[("todo", pal.ink_bold())])
        .right(&[(&count, pal.dim())])
        .draw(buf, pane, pal);
    let spin = spin_glyph(state.motion, state.tick_ms);
    for (step, y) in steps.iter().skip(first).take(room).zip(inner.y..) {
        let busy = state.view.is_busy();
        let (mark, hue, text) = match step.status {
            TodoStatus::Done => ("✓", pal.ok(), pal.dim()),
            TodoStatus::InProgress if busy => (spin.as_str(), pal.acc(), pal.ink()),
            TodoStatus::InProgress => ("·", pal.acc(), pal.ink()),
            TodoStatus::Pending => ("○", pal.line(), pal.text()),
        };
        let label = clip(&step.text, usize::from(inner.width.saturating_sub(4)));
        let row = [(mark.to_owned(), hue), (" ".to_owned(), text), (label, text)];
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(2), &row);
    }
    pane.height
}

/// The files the session changed. Returns the rows it took.
fn draw_files(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) -> u16 {
    let files = state.view.files.clone();
    if files.is_empty() || area.height < 3 {
        return 0;
    }
    let room = usize::from(area.height - 2);
    let shown = if files.len() > room { room - 1 } else { files.len() };
    let hidden = files.len() - shown;
    let height = shown + usize::from(hidden > 0) + 2;
    let pane = Rect::new(area.x, area.y, area.width, height as u16);
    let link = pal.dim().add_modifier(Modifier::UNDERLINED);
    let right = [("diff", link), ("  ", pal.text()), ("commit", link)];
    let inner = Pane::new(Hue::Warn, &[("files", pal.ink_bold())])
        .right(&right)
        .draw(buf, pane, pal);
    // Set in the top edge, two cells from the corner.
    let end = pane.right().saturating_sub(3);
    state.add_hit(Rect::new(end.saturating_sub(6), pane.y, 6, 1), "files:commit");
    state.add_hit(Rect::new(end.saturating_sub(12), pane.y, 4, 1), "files:diff");
    for (file, y) in files.iter().take(shown).zip(inner.y..) {
        let (letter, hue) = match file.kind {
            FileKind::Added => ("A ", pal.ok()),
            FileKind::Modified => ("M ", pal.warn()),
            FileKind::Deleted => ("D ", pal.err()),
        };
        let mut counts: Segs = Vec::new();
        if file.added > 0 {
            counts.push((format!("+{}", file.added), pal.ok()));
        }
        if file.removed > 0 {
            counts.push((format!(" −{}", file.removed), pal.err()));
        }
        let width = usize::from(inner.width.saturating_sub(2));
        let used: usize = counts.iter().map(|(text, _)| text.chars().count()).sum();
        let name = path_end(&file.path, width.saturating_sub(used + 3));
        let row = lr(vec![(letter.to_owned(), hue), (name, pal.cyan())], counts, width, pal);
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(2), &row);
        state.add_hit(
            Rect::new(inner.x, y, inner.width, 1),
            format!("files:open:{}", file.path),
        );
    }
    if hidden > 0 {
        let more = format!("and {hidden} more");
        put_segs(buf, inner.x + 1, inner.bottom() - 1, inner.width, &[(more, pal.dim())]);
        state.add_hit(Rect::new(inner.x, inner.bottom() - 1, inner.width, 1), "files:diff");
    }
    pane.height
}

/// What the session is doing. Returns the rows it took.
fn draw_now(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) -> u16 {
    let (word, hue) = match state.view.member_state {
        MemberState::Idle => ("ready", Hue::Line),
        MemberState::Thinking => ("thinking", Hue::Vio),
        MemberState::Tool => ("working", Hue::Ok),
        MemberState::NeedsYou => ("needs you", Hue::Acc),
    };
    let active = state.view.is_busy();
    let word_style = if active {
        pal.fg(pal.hue_color(hue)).add_modifier(Modifier::BOLD)
    } else {
        pal.dim()
    };
    let width = usize::from(area.width.saturating_sub(4));
    let turns = match state.view.turns() {
        0 => Vec::new(),
        turns => vec![("turn ".to_owned(), pal.dim()), (turns.to_string(), pal.ink())],
    };
    let mut rows: Vec<Segs> = Vec::new();
    if active {
        if let Some(step) = running_step(state) {
            rows.push(vec![(clip(&step, width), pal.text())]);
        }
        rows.push(lr(Vec::new(), turns, width, pal));
    } else {
        let failed = matches!(state.view.transcript.last(), Some(TranscriptItem::Error { .. }));
        let (label, style) = if failed {
            ("provider error", pal.err())
        } else {
            ("your turn", pal.dim())
        };
        rows.push(lr(
            vec![("· ".to_owned(), pal.line()), (label.to_owned(), style)],
            turns,
            width,
            pal,
        ));
    }
    let height = rows.len() as u16 + 2;
    if height > area.height {
        return 0;
    }
    let pane = Rect::new(area.x, area.y, area.width, height);
    let title = [("now", pal.dim()), (" ", pal.line()), (word, word_style)];
    let depth = if active { Depth::Alive } else { Depth::Flat };
    let light = if active { hue } else { Hue::Acc };
    let inner = Pane::new(light, &title).depth(depth).draw(buf, pane, pal);
    for (row, y) in rows.iter().zip(inner.y..) {
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(2), row);
    }
    height
}

/// The tool call that is running, as its command, file or search.
fn running_step(state: &AppState) -> Option<String> {
    state.view.transcript.iter().rev().find_map(|item| match item {
        TranscriptItem::Tool { arg, output: None, .. } => Some(arg.clone()),
        _ => None,
    })
}
