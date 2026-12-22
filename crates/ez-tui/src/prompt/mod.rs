//! The prompt box: wrapping, growth, folding, drawing and its slash command list.

pub mod paste;
pub mod slash;
pub mod wrap;

use ez_core::Look;
use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{ScrollMetrics, fill, put_right, put_segs, put_str, rounded_box, scrollbar};
use crate::prompt::wrap::{Wrapped, char_width, wrap};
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
    let (display, tokens, cursor) = paste::display(&state.input, state.input_cursor, &state.pastes);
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
    let needs = state.pending_approval.is_some() || state.member_state == MemberState::NeedsYou;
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
    let in_prompt = bar::STYLES.look(&state.styles).in_prompt() && !home;
    draw_prompt_foot(buf, Rect::new(x, y, width, h), state, pal, in_prompt, below);
    let accent = pal.acc().bg(surface);
    if inner.width > 0 && inner.height > 0 {
        put_str(buf, inner.x + 1, inner.y, 4, "ez ›", accent);
    }
    let tx = x + 7;
    if state.input.is_empty() {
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
        draw_prompt_lines(buf, x, y, width, tx, &lay, state, pal, surface, accent);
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
    slash::draw(buf, x, y, width, state, pal);
    h
}

fn placeholder(state: &AppState, home: bool) -> &'static str {
    let needs = state.pending_approval.is_some() || state.member_state == MemberState::NeedsYou;
    if needs {
        "y to allow, or type to reply"
    } else if home && !state.sessions.is_empty() {
        "ask for anything, or press enter to resume the first session"
    } else if state.member_state == MemberState::Idle {
        "ask for anything"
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

#[allow(clippy::too_many_arguments)]
fn draw_prompt_lines(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    width: u16,
    tx: u16,
    lay: &PromptLayout,
    state: &mut AppState,
    pal: Palette,
    surface: ratatui::style::Color,
    accent: Style,
) {
    let ink = pal.ink().bg(surface);
    for (visible, line_idx) in (lay.off..lay.off + lay.view).enumerate() {
        let row_y = y + 1 + visible as u16;
        let Some(line) = lay.wrapped.lines.get(line_idx) else {
            continue;
        };
        let start = lay.wrapped.starts.get(line_idx).copied().unwrap_or(0);
        let chars: Vec<char> = line.chars().collect();
        let coloured = slash_token_mask(&chars);
        let mut cx = tx;
        let mut tag_start: Option<(u16, char)> = None;
        for (j, ch) in chars.iter().enumerate() {
            let display_idx = start + j;
            let token = lay.tokens.get(display_idx).copied().flatten();
            let cw = char_width(*ch).max(1) as u16;
            let style = if token.is_some() {
                pal.cyan().bg(pal.s3)
            } else if coloured.get(j).copied().unwrap_or(false) {
                pal.cyan().bg(surface)
            } else {
                ink
            };
            put_cell(buf, cx, row_y, *ch, cw, style, width, x);
            if let Some(tok) = token {
                tag_start = match tag_start {
                    Some((sx, existing)) if existing == tok => Some((sx, existing)),
                    Some((sx, existing)) => {
                        state.add_hit(
                            Rect::new(sx, row_y, cx.saturating_sub(sx), 1),
                            format!("prompt:paste:{}", existing as u32),
                        );
                        Some((cx, tok))
                    }
                    None => Some((cx, tok)),
                };
            } else if let Some((sx, tok)) = tag_start.take() {
                state.add_hit(
                    Rect::new(sx, row_y, cx.saturating_sub(sx), 1),
                    format!("prompt:paste:{}", tok as u32),
                );
            }
            cx = cx.saturating_add(cw);
        }
        if let Some((sx, tok)) = tag_start {
            state.add_hit(
                Rect::new(sx, row_y, cx.saturating_sub(sx), 1),
                format!("prompt:paste:{}", tok as u32),
            );
        }
        if line_idx == lay.wrapped.row {
            draw_caret(buf, tx, row_y, lay.wrapped.col as u16, &chars, pal, accent, width, x);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_caret(
    buf: &mut Buffer,
    tx: u16,
    row_y: u16,
    col: u16,
    chars: &[char],
    pal: Palette,
    accent: Style,
    width: u16,
    x: u16,
) {
    let mut used = 0u16;
    let mut under = None;
    for ch in chars {
        if used == col {
            under = Some(*ch);
            break;
        }
        let cw = char_width(*ch).max(1) as u16;
        if col > used && col < used + cw {
            under = Some(*ch);
            break;
        }
        used += cw;
        if used > col {
            break;
        }
    }
    let cx = tx.saturating_add(col);
    if cx >= x + width.saturating_sub(1) {
        return;
    }
    match under {
        Some(ch) if !ch.is_whitespace() && ch != '\n' => {
            put_cell(buf, cx, row_y, ch, 1, pal.acc_rev(), width, x);
        }
        _ => {
            put_str(buf, cx, row_y, 1, "▌", accent);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn put_cell(buf: &mut Buffer, cx: u16, cy: u16, ch: char, cw: u16, style: Style, width: u16, x: u16) {
    if cx < x || cx >= x + width.saturating_sub(1) {
        return;
    }
    if let Some(cell) = buf.cell_mut((cx, cy)) {
        cell.set_char(ch).set_style(style);
    }
    if cw > 1
        && cx + 1 < x + width.saturating_sub(1)
        && let Some(cell) = buf.cell_mut((cx + 1, cy))
    {
        cell.set_char(' ').set_style(style);
    }
}

fn slash_token_mask(chars: &[char]) -> Vec<bool> {
    let mut mask = vec![false; chars.len()];
    let mut i = 0usize;
    while i < chars.len() {
        let after_space = i == 0 || chars[i - 1].is_whitespace();
        if after_space && (chars[i] == '@' || chars[i] == '/') {
            let mut end = i + 1;
            while end < chars.len() && is_token_char(chars[end]) {
                end += 1;
            }
            if end > i + 1 {
                for item in &mut mask[i..end] {
                    *item = true;
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    mask
}

fn is_token_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '/' | '-')
}
