//! The prompt box: wrapping, growth, folding, drawing and its slash command list.

pub mod files;
pub mod paste;
mod popup;
mod send;
pub mod slash;
mod text;
pub mod wrap;

use ez_core::Look;
use ez_core::WhileWorking;
use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{ScrollMetrics, fill, put_right, put_segs, put_str, rounded_box, scrollbar};
use crate::prompt::text::Painter;
use crate::prompt::wrap::{Wrapped, move_vertical, wrap};
use crate::store::AppState;
use crate::styles::bar;
use crate::theme::{Hue, Palette};

const TEXT_INSET: u16 = 11;
const MIN_CAP: usize = 6;

/// Computed prompt layout for one frame.
pub struct PromptLayout {
    /// Display text with paste tags expanded.
    pub display: String,
    /// Paste token behind each display character, if any.
    pub tokens: Vec<Option<char>>,
    /// Wrapped lines and caret placement.
    pub wrapped: Wrapped,
    /// Visible lines inside the cap.
    pub view: usize,
    /// First visible line index.
    pub off: usize,
    /// Width used to wrap text in cells.
    pub wrap_width: u16,
}

/// Computes wrapped lines, viewport height and scroll offset for the prompt.
pub fn layout(state: &AppState, width: u16, screen_height: u16) -> PromptLayout {
    let wrap_width = width.saturating_sub(TEXT_INSET).max(1);
    let (display, tokens, cursor) = paste::display(&state.view.input, state.view.input_cursor, &state.view.pastes);
    let wrapped = wrap(&display, cursor, usize::from(wrap_width));
    let cap = MIN_CAP.max(usize::from(screen_height / 3));
    let total = wrapped.lines.len();
    let view = total.min(cap);
    let max_off = total.saturating_sub(view);
    let off = if wrapped.row + 1 > view {
        (wrapped.row + 1 - view).min(max_off)
    } else {
        0
    };
    PromptLayout {
        display,
        tokens,
        wrapped,
        view,
        off,
        wrap_width,
    }
}

/// Height of the prompt box including its two border rows.
pub fn height(state: &AppState, width: u16, screen_height: u16) -> u16 {
    layout(state, width, screen_height).view as u16 + 2
}

/// Moves the caret one wrapped row up or down. False when it is already on the first or last row.
pub fn move_caret(state: &mut AppState, down: bool) -> bool {
    let (shown, _, cursor) = paste::display(&state.view.input, state.view.input_cursor, &state.view.pastes);
    let width = usize::from(state.prompt_wrap_width.max(1));
    let Some(target) = move_vertical(&shown, cursor, width, down) else {
        return false;
    };
    state.view.input_cursor = paste::stored_cursor(&state.view.input, &state.view.pastes, target);
    true
}

/// Draws the prompt box with its bottom row at `bottom_y` and returns its height.
pub fn draw(
    buf: &mut Buffer,
    x: u16,
    bottom_y: u16,
    width: u16,
    state: &mut AppState,
    pal: Palette,
    home: bool,
) -> u16 {
    let screen_height = state.viewport_height.max(1);
    let lay = layout(state, width, screen_height);
    state.prompt_wrap_width = lay.wrap_width;
    let h = lay.view as u16 + 2;
    let y = bottom_y.saturating_sub(h.saturating_sub(1));
    let needs = state.view.pending_approval.is_some() || state.view.member_state == MemberState::NeedsYou;
    let fill_color = if needs { pal.tint(Hue::Acc) } else { pal.s1 };
    let flat = pal.look == Look::Term16;
    let surface = if flat { pal.bg } else { fill_color };
    let below = lay.wrapped.lines.len().saturating_sub(lay.view + lay.off);
    let title = if lay.off > 0 {
        vec![(format!("↑ {} more", lay.off), pal.dim())]
    } else {
        Vec::new()
    };
    let rtitle = if lay.wrapped.lines.len() > 3 {
        vec![(format!("{} lines", lay.wrapped.lines.len()), pal.line())]
    } else {
        Vec::new()
    };
    let inner = rounded_box(
        buf,
        Rect::new(x, y, width, h),
        pal.acc(),
        pal.ink(),
        &title.iter().map(|(t, s)| (t.as_str(), *s)).collect::<Vec<_>>(),
        &rtitle.iter().map(|(t, s)| (t.as_str(), *s)).collect::<Vec<_>>(),
    );
    if !flat && inner.width > 0 && inner.height > 0 {
        fill(buf, inner, pal.text().bg(fill_color));
    }
    let in_prompt = bar::STYLES.look(&state.styles).in_prompt();
    draw_prompt_foot(buf, Rect::new(x, y, width, h), state, pal, in_prompt, below);
    let accent = pal.acc().bg(surface);
    if inner.width > 0 && inner.height > 0 {
        put_str(buf, inner.x + 1, inner.y, 4, "ez ›", accent);
    }
    let tx = x + 7;
    if state.view.input.is_empty() {
        if inner.width > 0 {
            put_str(buf, tx, y + 1, 1, "▌", accent);
            let ph = placeholder(state, home);
            put_str(
                buf,
                tx + 1,
                y + 1,
                width.saturating_sub(TEXT_INSET),
                ph,
                pal.line().bg(surface),
            );
        }
    } else {
        let area = Rect::new(tx, y + 1, width.saturating_sub(8), lay.view as u16);
        for (rect, token) in (Painter {
            buf,
            area,
            pal,
            surface,
        })
        .text(&lay)
        {
            state.add_hit(rect, format!("prompt:paste:{}", token as u32));
        }
    }
    scrollbar(
        buf,
        x + width.saturating_sub(1),
        y + 1,
        lay.view as u16,
        ScrollMetrics {
            total: lay.wrapped.lines.len(),
            view: lay.view,
            off: lay.off,
        },
        pal,
    );
    if state.view.is_busy() && !state.view.needs_you() && !home && !lay.wrapped.lines.concat().trim().is_empty() {
        send::draw(buf, Rect::new(x, y + h - 1, width, 1), state, pal);
    }
    let edge = Rect::new(x, y, width, h);
    slash::draw(buf, edge, state, pal);
    files::draw(buf, edge, state, pal);
    h
}

fn placeholder(state: &AppState, home: bool) -> &'static str {
    let needs = state.view.pending_approval.is_some() || state.view.member_state == MemberState::NeedsYou;
    if needs {
        "y then enter to allow, or type to reply"
    } else if home && !state.sessions.is_empty() {
        "ask for anything, or press enter to resume the first session"
    } else if state.view.member_state == MemberState::Idle {
        "ask for anything"
    } else if state.while_working == WhileWorking::Steer {
        "type to steer the running turn"
    } else {
        "type to add to the queue"
    }
}

fn draw_prompt_foot(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette, in_prompt: bool, below: usize) {
    let foot_y = area.y + area.height.saturating_sub(1);
    let x = area.x;
    let width = area.width;
    let rest = if below > 0 {
        Some((format!("↓ {below} more"), pal.dim()))
    } else {
        None
    };
    if in_prompt {
        let dials = bar::dials(state);
        let segs = bar::dial_words(&dials, " · ", pal);
        let mut cx = x + 3;
        put_str(buf, x + 2, foot_y, 1, " ", pal.text());
        if width > 4 {
            for (text, style) in segs {
                let len = text.chars().count() as u16;
                if cx + len > x + width - 2 {
                    break;
                }
                put_str(buf, cx, foot_y, len, &text, style);
                if let Some(index) = dial_index(&text, &dials) {
                    state.add_hit(Rect::new(cx, foot_y, len, 1), format!("bar:{}", dials[index].id));
                }
                cx += len;
            }
            if cx < x + width - 2 {
                put_str(buf, cx, foot_y, 1, " ", pal.text());
            }
        }
        if let Some((text, style)) = rest {
            let segs = [(" ", pal.text()), (text.as_str(), style), (" ", pal.text())];
            put_right(buf, x + width.saturating_sub(2), foot_y, &segs);
        }
    } else if let Some((text, style)) = rest {
        let segs = [(" ", pal.text()), (text.as_str(), style), (" ", pal.text())];
        put_segs(buf, x + 2, foot_y, width.saturating_sub(4), &segs);
    }
}

fn dial_index(text: &str, dials: &[bar::Dial]) -> Option<usize> {
    dials.iter().position(|dial| dial.label == text)
}
