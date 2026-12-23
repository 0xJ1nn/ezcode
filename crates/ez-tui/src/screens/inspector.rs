//! The right panel: what is happening now. The numbers of the session are in the bar under the prompt.

use ez_protocol::{ChangedFile, FileKind, MemberState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{Depth, Pane, Segs, clip, columns, gauge, lr, put_segs, shim, spin_glyph, squares};
use crate::screens::diff::path_end;
use crate::store::{AppState, TodoStatus, TranscriptItem};
use crate::theme::{Hue, Palette};

/// Rows of the speed graph.
const GRAPH: u16 = 4;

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
    // The gauge takes a row, where there is plenty of room.
    let gauged = u16::from(is_roomy(area, pal));
    let room = usize::from(area.height - 2 - gauged).min(steps.len());
    // A list that does not fit shows the part the work is in.
    let at = steps
        .iter()
        .position(|step| step.status != TodoStatus::Done)
        .unwrap_or(steps.len());
    let first = at.saturating_sub(room / 2).min(steps.len() - room);
    let pane = Rect::new(area.x, area.y, area.width, room as u16 + 2 + gauged);
    let counted = if pal.is_lit() {
        pal.vio().add_modifier(Modifier::BOLD)
    } else {
        pal.dim()
    };
    let inner = Pane::new(Hue::Vio, &[("todo", pal.ink_bold())])
        .right(&[(&count, counted)])
        .draw(buf, pane, pal);
    if gauged > 0 {
        let cells = usize::from(inner.width.saturating_sub(2));
        let share = done as f64 / steps.len() as f64;
        let segs = gauge(share, cells, &[Hue::Vio, Hue::Rose], pal);
        put_segs(buf, inner.x + 1, inner.y, inner.width, &segs);
    }
    let spin = spin_glyph(state.motion, state.tick_ms);
    for (step, y) in steps.iter().skip(first).take(room).zip(inner.y + gauged..) {
        let busy = state.view.is_busy();
        let (mark, hue, text) = match step.status {
            TodoStatus::Done => ("✓", pal.ok(), pal.dim()),
            TodoStatus::InProgress if busy => (spin.as_str(), pal.acc(), pal.ink_bold()),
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
    // The names matter more than the squares: with the squares, a name has this much room.
    let name_room = usize::from(inner.width).saturating_sub(15);
    let name = |file: &ChangedFile| match file.path.rsplit_once('/') {
        // The folder in front of it shrinks to two signs.
        Some((_, name)) => name.chars().count() + 2,
        None => file.path.chars().count(),
    };
    let squared = pal.is_lit() && files.iter().all(|file| name(file) <= name_room);
    for (file, y) in files.iter().take(shown).zip(inner.y..) {
        let (letter, hue) = match file.kind {
            FileKind::Added => ("A ", pal.ok()),
            FileKind::Modified => ("M ", pal.warn()),
            FileKind::Deleted => ("D ", pal.err()),
        };
        let counts = file_counts(file, squared, pal);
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

/// Whether a panel has the height for more than the words.
fn is_roomy(area: Rect, pal: Palette) -> bool {
    pal.is_lit() && area.height > 24
}

/// Added and removed lines, with their share as three squares where there is room for them.
fn file_counts(file: &ChangedFile, squared: bool, pal: Palette) -> Segs {
    let count = |sign: &str, lines: u64| {
        if lines > 0 {
            format!("{sign}{lines}")
        } else {
            String::new()
        }
    };
    let (added, removed) = (count("+", file.added), count(" −", file.removed));
    if !squared {
        return vec![(added, pal.ok()), (removed, pal.err())];
    }
    let mut out = squares(file.added, file.removed, 3, pal);
    out.push((format!("{added:>4}"), pal.ok()));
    out.push((format!("{removed:<3}"), pal.err()));
    out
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
        let speed = state
            .view
            .speed
            .tokens_per_second(state.tick_ms)
            .map_or_else(Vec::new, |speed| {
                vec![(format!("~{speed}"), pal.ink_bold()), (" tok/s".to_owned(), pal.dim())]
            });
        rows.push(lr(speed, turns, width, pal));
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
    let graph = if active && !state.view.needs_you() && is_roomy(area, pal) {
        GRAPH
    } else {
        0
    };
    let height = rows.len() as u16 + 2 + graph;
    if height > area.height {
        return 0;
    }
    let pane = Rect::new(area.x, area.y, area.width, height);
    let moving = active && !state.view.needs_you();
    let words = if moving {
        shim(word, state.tick_ms, state.motion, word_style, pal)
    } else {
        vec![(word.to_owned(), word_style)]
    };
    let mut title = vec![("now", pal.dim()), (" ", pal.line())];
    title.extend(words.iter().map(|(text, style)| (text.as_str(), *style)));
    let depth = if active { Depth::Alive } else { Depth::Flat };
    let light = if active { hue } else { Hue::Acc };
    let inner = Pane::new(light, &title).depth(depth).draw(buf, pane, pal);
    for (row, y) in rows.iter().zip(inner.y..) {
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(2), row);
    }
    if graph > 0 {
        let place = Rect::new(
            inner.x + 1,
            inner.bottom() - graph,
            inner.width.saturating_sub(2),
            graph,
        );
        draw_speed(buf, place, state, hue, pal);
    }
    height
}

/// How fast text came in over the last seconds, on a faint ground line.
fn draw_speed(buf: &mut Buffer, area: Rect, state: &AppState, hue: Hue, pal: Palette) {
    let ground = "▁".repeat(usize::from(area.width));
    let faint = pal.fg(pal.glow(hue, 0.3));
    put_segs(buf, area.x, area.bottom() - 1, area.width, &[(ground, faint)]);
    let values = state.view.speed.graph(state.tick_ms, usize::from(area.width));
    columns(buf, area, &values, &[hue, Hue::Vio, Hue::Rose], pal);
}

/// The tool call that is running, as its command, file or search.
fn running_step(state: &AppState) -> Option<String> {
    state.view.transcript.iter().rev().find_map(|item| match item {
        TranscriptItem::Tool { arg, output: None, .. } => Some(arg.clone()),
        _ => None,
    })
}
