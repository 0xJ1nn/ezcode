//! Left side of the bottom bar: folder, changed files, and todo step progress.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{clip, gauge_with, put_str};
use crate::prompt::wrap::cells;
use crate::store::{AppState, TodoStatus};
use crate::styles::DrawCtx;
use crate::theme::Hue;

const CHANGES: &str = "files:diff";
const FOLDER: &str = "header:folder";
/// Cells of the gauge of the steps.
const GAUGE: usize = 6;
/// A step in fewer cells than this says nothing.
const LEAST_STEP: usize = 10;

type Part = (String, Style, Option<&'static str>);

/// Draws as much of it as fits in `area`, which is one row.
pub fn draw(ctx: &mut DrawCtx, state: &mut AppState, area: Rect) {
    let room = usize::from(area.width);
    if room == 0 {
        return;
    }
    // What does not fit gives way in order: full folder path, gauge, "files" word, folder, files.
    let fitting = (0..6)
        .map(|level| groups(ctx, state, level))
        .find(|groups| width(groups) <= room);
    let mut groups = fitting.unwrap_or_default();
    name_step(ctx, state, &mut groups, room);
    let mut x = area.x;
    for (idx, group) in groups.into_iter().enumerate() {
        if idx > 0 {
            x = put_str(ctx.buf, x, area.y, 3, " · ", ctx.pal.line());
        }
        for (text, style, target) in group {
            let len = cells(&text) as u16;
            put_str(ctx.buf, x, area.y, len, &text, style);
            if let Some(target) = target {
                state.add_hit(Rect::new(x, area.y, len, 1), target);
            }
            x += len;
        }
    }
}

fn width(groups: &[Vec<Part>]) -> usize {
    let text: usize = groups.iter().flatten().map(|(text, ..)| cells(text)).sum();
    text + groups.len().saturating_sub(1) * 3
}

fn groups(ctx: &DrawCtx, state: &AppState, level: u8) -> Vec<Vec<Part>> {
    let dir = if level < 4 {
        folder(ctx, state, level == 0)
    } else {
        Vec::new()
    };
    let files = if level < 5 {
        files(ctx, state, level < 3)
    } else {
        Vec::new()
    };
    let mut groups = vec![dir, files, steps(ctx, state, level < 2)];
    groups.retain(|group| !group.is_empty());
    groups
}

fn folder(ctx: &DrawCtx, state: &AppState, full: bool) -> Vec<Part> {
    if state.view.cwd.is_empty() {
        return Vec::new();
    }
    let label = if full {
        state.view.cwd.clone()
    } else {
        state
            .view
            .cwd
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&state.view.cwd)
            .to_owned()
    };
    vec![(label, ctx.pal.dim(), Some(FOLDER))]
}

fn steps(ctx: &DrawCtx, state: &AppState, gauged: bool) -> Vec<Part> {
    let pal = ctx.pal;
    let all = state.view.todo.len();
    if all == 0 {
        return Vec::new();
    }
    let done = steps_done(state);
    let mut out: Vec<Part> = Vec::new();
    if gauged {
        let share = done as f64 / all as f64;
        let bar = gauge_with('━', share, GAUGE, &[Hue::Vio, Hue::Acc, Hue::Cyan], pal);
        out.extend(bar.into_iter().map(|(text, style)| (text, style, None)));
        out.push((" ".to_owned(), pal.text(), None));
    }
    let style = if done == all {
        pal.ok()
    } else {
        pal.vio().add_modifier(Modifier::BOLD)
    };
    out.push((format!("{done}/{all}"), style, None));
    out
}

fn steps_done(state: &AppState) -> usize {
    let done = |status| status == TodoStatus::Done;
    state.view.todo.iter().filter(|step| done(step.status)).count()
}

/// Puts the step the work is at behind the count, in the room that is left.
fn name_step(ctx: &DrawCtx, state: &AppState, groups: &mut [Vec<Part>], room: usize) {
    let left = room.saturating_sub(width(groups) + 2);
    let step = state.view.todo.iter().find(|step| step.status != TodoStatus::Done);
    if let (Some(step), Some(last)) = (step, groups.last_mut())
        && !state.view.todo.is_empty()
        && left >= LEAST_STEP
    {
        let name = format!("  {}", clip(&step.text, left));
        last.push((name, ctx.pal.dim(), None));
    }
}

fn files(ctx: &DrawCtx, state: &AppState, worded: bool) -> Vec<Part> {
    let pal = ctx.pal;
    let files = &state.view.files;
    if files.is_empty() {
        return Vec::new();
    }
    let added: u64 = files.iter().map(|file| file.added).sum();
    let removed: u64 = files.iter().map(|file| file.removed).sum();
    let mut words: Vec<(String, Style)> = Vec::new();
    if worded {
        let word = if files.len() == 1 { "file" } else { "files" };
        words.push((format!("{} {word}", files.len()), pal.dim()));
    }
    if added > 0 || !worded {
        words.push((format!("+{added}"), pal.ok()));
    }
    if removed > 0 {
        words.push((format!("−{removed}"), pal.err()));
    }
    let mut out: Vec<Part> = Vec::new();
    for (text, style) in words {
        if !out.is_empty() {
            out.push((" ".to_owned(), pal.text(), Some(CHANGES)));
        }
        out.push((text, style, Some(CHANGES)));
    }
    out
}
