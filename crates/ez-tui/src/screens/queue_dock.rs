//! The messages written while a turn runs, in lines over the prompt.

use ez_protocol::WhileWorking;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{clip, put_right, put_segs, select_row};
use crate::prompt::wrap::cells;
use crate::store::AppState;
use crate::theme::Palette;

/// Messages shown at once; the rest are counted.
const SHOWN: usize = 4;

/// Rows the dock takes, 0 when nothing waits. The last one keeps it off the prompt.
pub(super) fn height(state: &AppState) -> u16 {
    let waiting = state.view.steering.len() + state.view.queued.len();
    if waiting == 0 {
        return 0;
    }
    let more = usize::from(waiting > SHOWN);
    (waiting.min(SHOWN) + more + 1) as u16
}

/// Draws the messages on their way in, then the ones that wait, with what can be done to each.
pub(super) fn draw(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    if area.height == 0 {
        return;
    }
    let steering = state.view.steering.clone();
    let queued = state.view.queued.clone();
    if !queued.is_empty() {
        state.queue_focus = state.queue_focus.map(|index| index.min(queued.len().saturating_sub(1)));
    } else {
        state.queue_focus = None;
    }
    let focus = state.queue_focus;
    draw_header(buf, area, state, &queued, focus, pal);
    let mut y = area.y + 1;
    let steering_cap = if focus.is_some() && !queued.is_empty() {
        SHOWN.saturating_sub(1)
    } else {
        SHOWN
    };
    let steering_shown = steering.len().min(steering_cap);
    for text in steering.iter().take(steering_shown) {
        let room = usize::from(area.width.saturating_sub(26));
        let segs = [("↳  ".to_owned(), pal.warn()), (first_line(text, room), pal.text())];
        put_segs(buf, area.x, y, area.width, &segs);
        put_right(buf, area.right(), y, &[("read before the next step", pal.dim())]);
        y += 1;
    }
    let room = SHOWN.saturating_sub(steering_shown);
    let rows = Rect::new(area.x, y, area.width, room as u16);
    draw_queued(buf, area, state, &queued, rows, focus, pal);
}

fn draw_header(
    buf: &mut Buffer,
    area: Rect,
    state: &mut AppState,
    queued: &[String],
    focus: Option<usize>,
    pal: Palette,
) {
    if queued.is_empty() {
        draw_choice(buf, area, state, pal);
        return;
    }
    if focus.is_some() {
        let full = "queue actions  ↑↓ pick  s steer  n steer now  e edit  x drop  esc done";
        let hint = if cells(full) > usize::from(area.width) {
            vec![
                ("queue", pal.acc_bold()),
                ("  ↑↓ pick  s steer  n now  e edit  x drop  esc done", pal.dim()),
            ]
        } else {
            vec![
                ("queue actions", pal.acc_bold()),
                ("  ↑↓ pick  s steer  n steer now  e edit  x drop  esc done", pal.dim()),
            ]
        };
        put_segs(buf, area.x, area.y, area.width, &hint);
        return;
    }
    let head = [
        ("queued", pal.dim()),
        (" · sent when the turn ends", pal.line()),
        ("   alt+q actions", pal.dim()),
    ];
    put_segs(buf, area.x, area.y, area.width.saturating_sub(24), &head);
    draw_choice(buf, area, state, pal);
}

fn draw_queued(
    buf: &mut Buffer,
    area: Rect,
    state: &mut AppState,
    queued: &[String],
    rows: Rect,
    focus: Option<usize>,
    pal: Palette,
) {
    let room = usize::from(rows.height);
    let cap = if focus.is_some() && !queued.is_empty() {
        SHOWN - 1
    } else {
        SHOWN
    };
    let steering = state.view.steering.len();
    let hidden_above = steering.saturating_sub(steering.min(cap));
    let mut y = rows.y;
    let first = focus.map_or(0, |index| index.saturating_sub(room.saturating_sub(1)));
    let shown = queued.len().saturating_sub(first).min(room);
    for (offset, text) in queued.iter().skip(first).take(room).enumerate() {
        let index = first + offset;
        let selected = focus == Some(index);
        let actions: [(&str, Style, &str); 4] = [
            ("steer", pal.warn(), "steer"),
            ("steer now", pal.warn().add_modifier(Modifier::BOLD), "now"),
            ("edit", pal.dim(), "edit"),
            ("×", pal.dim(), "drop"),
        ];
        let width: usize = actions.iter().map(|(word, ..)| cells(word) + 2).sum::<usize>() - 2;
        let mut x = area.right().saturating_sub(width as u16);
        let row_x = if selected {
            select_row(buf, area.x, y, area.width, pal);
            area.x + 2
        } else {
            area.x
        };
        let left = usize::from(x.saturating_sub(row_x + 5));
        let text_style = if selected { pal.ink_bold() } else { pal.text() };
        let segs = [
            (format!("{}  ", index + 1), pal.line()),
            (first_line(text, left), text_style),
        ];
        put_segs(buf, row_x, y, area.width.saturating_sub(row_x - area.x), &segs);
        for (word, style, action) in actions {
            let len = cells(word) as u16;
            put_segs(buf, x, y, len, &[(word, style)]);
            state.add_hit(Rect::new(x, y, len, 1), format!("queue:{action}:{index}"));
            x += len + 2;
        }
        y += 1;
    }
    let more = match (hidden_above + first, queued.len().saturating_sub(first + shown)) {
        (0, 0) => String::new(),
        (0, below) => format!("   and {below} more"),
        (above, 0) => format!("   {above} above"),
        (above, below) => format!("   {above} above   and {below} more"),
    };
    put_segs(buf, area.x, y, area.width, &[(more, pal.dim())]);
}

/// What Enter does while a turn runs. It is a choice that is kept.
fn draw_choice(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let steer = state.while_working == WhileWorking::Steer;
    let sign = |on: bool, hue: Style| if on { ("● ", hue) } else { ("○ ", pal.line()) };
    let word = |on: bool| if on { pal.ink() } else { pal.dim() };
    let segs = [
        ("enter  ", pal.line()),
        sign(!steer, pal.acc()),
        ("queue  ", word(!steer)),
        sign(steer, pal.warn()),
        ("steer", word(steer)),
    ];
    put_right(buf, area.right(), area.y, &segs);
    let right = area.right();
    state.add_hit(Rect::new(right.saturating_sub(16), area.y, 7, 1), "queue:choose:queue");
    state.add_hit(Rect::new(right.saturating_sub(7), area.y, 7, 1), "queue:choose:steer");
}

fn first_line(text: &str, room: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    let more = if text.lines().nth(1).is_some() { " …" } else { "" };
    clip(&format!("{line}{more}"), room)
}
