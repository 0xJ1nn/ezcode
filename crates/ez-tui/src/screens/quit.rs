//! Quit while sessions run: which ones, and what to do with them.

use ratatui::buffer::Buffer;
use ratatui::layout::{Margin, Rect};

use crate::kit::{Depth, Pane, clip, dim_backdrop, fill, put_right, put_str, select_row};
use crate::screens::session::draw_behind;
use crate::store::glide::{Glide, Way};
use crate::store::{AppState, Leaving, SessionView};
use crate::styles::tabs::mark;
use crate::theme::{Hue, Palette};

/// Rows of the dialog that are neither a session nor a choice, its border included.
const OTHER_ROWS: usize = 6;

/// Draws the dialog over the session.
pub fn draw_quit(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let there = state.glides.to(Glide::Dialog, Way::IN);
    dim_backdrop(buf, there, pal);
    let running: Vec<&SessionView> = state.running().collect();
    let (count, choices) = (running.len(), state.leaving_choices());
    // The sessions have a free row below them.
    let gap = usize::from(count > 0);
    let dialog_width = 72_u16.min(area.width.saturating_sub(2)).max(16);
    let tall = 2 + OTHER_ROWS + gap + count.min(1) + 2 * choices.len();
    let stack = dialog_width.saturating_sub(4) < 64 && usize::from(area.height) >= tall;
    let extra = if stack { choices.len() } else { 0 };
    let room = usize::from(area.height).saturating_sub(2 + OTHER_ROWS + gap + choices.len() + extra);
    let listed = count.min(room);
    let height = (listed + gap + choices.len() + OTHER_ROWS + extra) as u16;
    let dialog = center_dialog(buf, area, (72, height), ("quit ez?", Hue::Warn), pal);
    let words = Rect::new(dialog.x + 1, dialog.y, dialog.width.saturating_sub(2), dialog.height);
    let headline = match count {
        0 => "All sessions have finished.".to_owned(),
        1 => "1 session is still running.".to_owned(),
        many => format!("{many} sessions are still running."),
    };
    put_str(buf, words.x, words.y + 1, words.width, &headline, pal.ink());
    let mut y = words.y + 3;
    for (row, view) in running.iter().take(listed).enumerate() {
        if row + 1 == listed && listed < count {
            let more = format!("and {} more", count - row);
            put_str(buf, words.x + 2, y, words.width, &more, pal.dim());
        } else {
            draw_session(buf, Rect { y, height: 1, ..words }, state, view, pal);
        }
        y += 1;
    }
    y += gap as u16;
    let picked = state.leaving_index();
    let mut hits = Vec::new();
    for (index, choice) in choices.iter().enumerate() {
        if y >= dialog.bottom() {
            break;
        }
        let row_height = 1 + u16::from(stack);
        let row = Rect::new(dialog.x, y, dialog.width, row_height);
        let ink = if index == picked {
            select_row(buf, row.x, y, row.width, pal);
            pal.ink_bold()
        } else {
            pal.ink()
        };
        let (label, outcome) = words_of(*choice, count);
        put_str(buf, words.x, y, words.width, label, ink);
        if stack {
            put_str(buf, words.x, y + 1, words.width, outcome, pal.dim());
            y += 2;
        } else {
            put_str(buf, words.x + 30, y, words.width.saturating_sub(30), outcome, pal.dim());
            y += 1;
        }
        hits.push((row, format!("quit:{index}")));
    }
    let outer = dialog.outer(Margin::new(1, 1));
    state.dialog = Some((outer, there));
    state.add_hit(Rect::new(outer.right().saturating_sub(13), outer.y, 11, 1), "key:back");
    for (row, target) in hits {
        state.add_hit(row, target);
    }
}

/// One running session: its title, whether it needs an answer, and what is queued.
fn draw_session(buf: &mut Buffer, row: Rect, state: &AppState, view: &SessionView, pal: Palette) {
    let (sign, hue) = mark(state, view);
    put_str(buf, row.x, row.y, 1, &sign.to_string(), pal.fg(pal.hue_color(hue)));
    let (mut now, style) = if view.needs_you() {
        ("needs you".to_owned(), pal.acc_bold())
    } else {
        ("running".to_owned(), pal.ok())
    };
    if !view.queued.is_empty() {
        now.push_str(&format!(" · {} queued", view.queued.len()));
    }
    let room = usize::from(row.width).saturating_sub(now.chars().count() + 4);
    put_str(buf, row.x + 2, row.y, row.width, &clip(&view.title, room), pal.ink());
    put_right(buf, row.right(), row.y, &[(now, style)]);
}

/// A choice, and what it does to ez and to the running sessions.
const fn words_of(choice: Leaving, running: usize) -> (&'static str, &'static str) {
    match (choice, running) {
        (Leaving::KeepRunning, 1) => ("keep running in background", "ez quits, the session continues"),
        (Leaving::KeepRunning, _) => ("keep running in background", "ez quits, the sessions continue"),
        (Leaving::Stop, 0) => ("quit", "ez quits"),
        (Leaving::Stop, 1) => ("stop and quit", "ez quits, the session stops"),
        (Leaving::Stop, _) => ("stop and quit", "ez quits, the sessions stop"),
        (Leaving::Stay, 0) => ("stay in ez", "ez stays open"),
        (Leaving::Stay, _) => ("stay in ez", "nothing stops, ez stays open"),
    }
}

/// Draws the frame in the middle of the window and returns the room inside it.
fn center_dialog(buf: &mut Buffer, area: Rect, (w, h): (u16, u16), (title, hue): (&str, Hue), pal: Palette) -> Rect {
    let dw = w.min(area.width.saturating_sub(2)).max(16);
    let dh = h.min(area.height.saturating_sub(2)).max(6);
    let x = area.x + area.width.saturating_sub(dw) / 2;
    let y = area.y + area.height.saturating_sub(dh) / 2;
    if x < area.x + 2 {
        // The edges of the session would stand right against those of the dialog.
        fill(buf, Rect::new(area.x, y, area.width, dh), pal.canvas());
    }
    Pane::new(hue, &[(title, pal.ink_bold())])
        .right(&[("esc", pal.ink_bold()), (" close", pal.dim())])
        .depth(Depth::Raised)
        .draw(buf, Rect::new(x, y, dw, dh), pal)
}
