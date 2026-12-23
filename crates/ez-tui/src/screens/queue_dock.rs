//! The messages written while a turn runs, in lines over the prompt.

use ez_core::WhileWorking;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{clip, put_right, put_segs};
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
    let head = [("queued", pal.dim()), (" · sent when the turn ends", pal.line())];
    if !queued.is_empty() {
        put_segs(buf, area.x, area.y, area.width.saturating_sub(24), &head);
    }
    draw_choice(buf, area, state, pal);
    let mut y = area.y + 1;
    for text in steering.iter().take(SHOWN) {
        let room = usize::from(area.width.saturating_sub(26));
        let segs = [("↳  ".to_owned(), pal.warn()), (first_line(text, room), pal.text())];
        put_segs(buf, area.x, y, area.width, &segs);
        put_right(buf, area.right(), y, &[("read before the next step", pal.dim())]);
        y += 1;
    }
    let room = SHOWN.saturating_sub(steering.len());
    for (index, text) in queued.iter().take(room).enumerate() {
        let actions: [(&str, Style, &str); 4] = [
            ("steer", pal.warn(), "steer"),
            ("steer now", pal.warn().add_modifier(Modifier::BOLD), "now"),
            ("edit", pal.dim(), "edit"),
            ("×", pal.dim(), "drop"),
        ];
        let width: usize = actions.iter().map(|(word, ..)| word.chars().count() + 2).sum::<usize>() - 2;
        let mut x = area.right().saturating_sub(width as u16);
        let left = usize::from(x.saturating_sub(area.x + 5));
        let segs = [
            (format!("{}  ", index + 1), pal.line()),
            (first_line(text, left), pal.text()),
        ];
        put_segs(buf, area.x, y, area.width, &segs);
        for (word, style, action) in actions {
            let len = word.chars().count() as u16;
            put_segs(buf, x, y, len, &[(word, style)]);
            state.add_hit(Rect::new(x, y, len, 1), format!("queue:{action}:{index}"));
            x += len + 2;
        }
        y += 1;
    }
    let hidden = (steering.len() + queued.len()).saturating_sub(SHOWN);
    if hidden > 0 {
        put_segs(
            buf,
            area.x,
            y,
            area.width,
            &[(format!("   and {hidden} more"), pal.dim())],
        );
    }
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
