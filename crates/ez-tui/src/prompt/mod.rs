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

use crate::kit::{Depth, Pane, ScrollMetrics, fill, put_right, put_segs, put_str, scrollbar, tint_rect};
use crate::prompt::text::Painter;
use crate::prompt::wrap::{Wrapped, cells, move_vertical, wrap};
use crate::store::AppState;
use crate::styles::bar;
use crate::theme::{Hue, Palette};

const TEXT_INSET: u16 = 11;
const MIN_CAP: usize = 6;
/// Rows for text in an empty prompt.
const ROWS: usize = 2;
/// A window lower than this has one row for text until more is typed.
const LOW: u16 = 20;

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
    /// Rows the box has for text, some of them empty while little is typed.
    pub rows: usize,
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
        rows: view.max(if screen_height < LOW { 1 } else { ROWS }),
        off,
        wrap_width,
    }
}

/// Height of the prompt box including its two border rows.
pub fn height(state: &AppState, width: u16, screen_height: u16) -> u16 {
    layout(state, width, screen_height).rows as u16 + 2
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
    let h = lay.rows as u16 + 2;
    let y = bottom_y.saturating_sub(h.saturating_sub(1));
    let needs = state.view.pending_approval.is_some() || state.view.member_state == MemberState::NeedsYou;
    let fill_color = if needs { pal.tint(Hue::Acc) } else { pal.s1 };
    let flat = pal.look == Look::Term16;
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
    let title: Vec<_> = title.iter().map(|(text, style)| (text.as_str(), *style)).collect();
    let rtitle: Vec<_> = rtitle.iter().map(|(text, style)| (text.as_str(), *style)).collect();
    let edge = Rect::new(x, y, width, h);
    let pane = Pane::new(Hue::Acc, &title).right(&rtitle).depth(Depth::Alive);
    let inner = pane.draw(buf, edge, pal);
    if pal.is_lit() {
        // The one place to write has a surface of its own.
        let k = if needs { 0.22 } else { 0.148 };
        tint_rect(buf, inner, pal.glow(Hue::Acc, k));
    } else if !flat {
        fill(buf, inner, pal.text().bg(fill_color));
    }
    let sends =
        state.view.is_busy() && !state.view.needs_you() && !home && !lay.wrapped.lines.concat().trim().is_empty();
    let foot = Rect::new(x, y + h - 1, width, 1);
    let rest = (below > 0).then(|| format!("↓ {below} more"));
    let kept = if sends {
        send::width(state, pal)
    } else {
        rest.as_ref().map_or(0, |text| cells(text) + 3)
    };
    draw_foot(buf, foot, state, pal, rest.as_deref(), kept);
    let accent = pal.acc();
    if inner.width > 0 && inner.height > 0 {
        put_str(buf, inner.x + 1, inner.y, 4, "ez ›", accent);
    }
    let tx = x + 7;
    if state.view.input.is_empty() {
        if inner.width > 0 {
            put_str(buf, tx, y + 1, 1, "▌", accent);
            let ph = placeholder(state, home);
            put_str(buf, tx + 1, y + 1, width.saturating_sub(TEXT_INSET), ph, pal.line());
        }
    } else {
        let area = Rect::new(tx, y + 1, width.saturating_sub(8), lay.view as u16);
        for (rect, token) in (Painter { buf, area, pal }).text(&lay) {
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
    if sends {
        send::draw(buf, foot, state, pal);
    }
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

/// Draws the bottom edge: the dials at its left, and `rest` at its right. The dials leave `kept` cells free there.
fn draw_foot(buf: &mut Buffer, foot: Rect, state: &mut AppState, pal: Palette, rest: Option<&str>, kept: usize) {
    let (x, y, width) = (foot.x, foot.y, foot.width);
    let rest = rest.map(|text| [(" ", pal.text()), (text, pal.dim()), (" ", pal.text())]);
    if !bar::STYLES.look(&state.styles).in_prompt() {
        if let Some(segs) = rest {
            put_segs(buf, x + 2, y, width.saturating_sub(4), &segs);
        }
        return;
    }
    let mut dials = bar::dials(state);
    let room = usize::from(width).saturating_sub(kept + 5);
    bar::fit(&mut dials, room, |dials| {
        dials.iter().map(|dial| cells(&dial.label) + 3).sum::<usize>() - 3
    });
    put_str(buf, x + 2, y, 1, " ", pal.text());
    let mut cx = x + 3;
    // A separator stands between two dials, so every other word is one.
    for (at, (text, style)) in bar::dial_words(&dials, " · ", pal).into_iter().enumerate() {
        let len = cells(&text) as u16;
        if cx + len + 2 > x + width {
            break;
        }
        put_str(buf, cx, y, len, &text, style);
        if at % 2 == 0 {
            state.add_hit(Rect::new(cx, y, len, 1), format!("bar:{}", dials[at / 2].id));
        }
        cx += len;
    }
    if cx + 2 < x + width {
        put_str(buf, cx, y, 1, " ", pal.text());
    }
    if let Some(segs) = rest {
        put_right(buf, x + width.saturating_sub(2), y, &segs);
    }
}
