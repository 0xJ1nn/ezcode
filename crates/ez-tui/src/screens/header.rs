//! Shared header bar, footer key bar, and prompt box matching `brand/tui/src/parts.js`.

use ez_core::Look;
use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{fill, keycap, put_right, put_str, rounded_box};
use crate::layout::SizeTier;
use crate::store::{AppState, TranscriptItem};
use crate::styles::bar;
use crate::theme::{Hue, Palette};

/// Returns the active braille spinner glyph or a quiet dot when motion is off.
pub fn spin_glyph(state: &AppState) -> String {
    crate::kit::spin_glyph(state.motion, state.tick_ms)
}

/// Renders the single-row top header: brand, folder, branch, errors and needs you.
pub fn draw_header(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    fill(buf, Rect::new(area.x, area.y, area.width, 1), pal.ink());
    let running = matches!(state.member_state, MemberState::Thinking | MemberState::Tool);
    let mut x = area.x + 1;
    let logo_start = x;
    x = put_str(buf, x, area.y, 2, "›", pal.acc_bold());
    x = put_str(buf, x, area.y, 2, "ez", pal.ink_bold());
    x = put_str(buf, x, area.y, 1, if running { "▌" } else { " " }, pal.acc());
    state.add_hit(
        Rect::new(logo_start, area.y, x.saturating_sub(logo_start), 1),
        "header:logo",
    );
    x += 1;
    let folder = if tier == SizeTier::Narrow {
        short_folder(&state.cwd).to_owned()
    } else {
        state.cwd.clone()
    };
    let fx = x;
    x = put_str(buf, x, area.y, folder.chars().count() as u16, &folder, pal.text());
    state.add_hit(Rect::new(fx, area.y, x.saturating_sub(fx), 1), "header:folder");
    x += 1;
    put_str(
        buf,
        x,
        area.y,
        state.branch.chars().count() as u16,
        &state.branch,
        pal.vio(),
    );
    let mut right: Vec<(String, ratatui::style::Style)> = Vec::new();
    let has_error = matches!(state.transcript.last(), Some(TranscriptItem::Error { .. }));
    if has_error {
        let text = if tier == SizeTier::Narrow {
            " ✗ error "
        } else {
            " ✗ provider error "
        };
        right.push((
            text.to_owned(),
            pal.err().add_modifier(Modifier::BOLD).bg(pal.tint(Hue::Err)),
        ));
        right.push((" ".to_owned(), pal.text()));
    }
    let needs = usize::from(state.pending_approval.is_some() || state.member_state == MemberState::NeedsYou);
    if needs > 0 {
        let word = if needs > 1 { "need you" } else { "needs you" };
        let label = format!(" ● {needs} {word} ");
        right.push((label, pal.acc_rev().add_modifier(Modifier::BOLD)));
    }
    let right_len = right.iter().map(|(t, _)| t.chars().count()).sum::<usize>() as u16;
    put_right(buf, area.x + area.width, area.y, &right);
    if has_error {
        state.add_hit(
            Rect::new(area.x + area.width - right_len, area.y, 18.min(right_len), 1),
            "models:login",
        );
    }
    if needs > 0 {
        let start = (area.x + area.width).saturating_sub(right_len);
        state.add_hit(Rect::new(start, area.y, right_len, 1), "header:needs");
    }
}

/// Renders the bottom key bar as keycaps, shortening labels then dropping trailing items on narrow widths.
pub fn draw_keys(buf: &mut Buffer, area: Rect, items: &[(&str, &str, &str)], state: &mut AppState, pal: Palette) {
    let y = area.y + area.height - 1;
    fill(buf, Rect::new(area.x, y, area.width, 1), pal.ink());
    let narrow = area.width < 100;
    let gap = if narrow { 2 } else { 3 };
    let mut x = area.x + 1;
    for &(key, label, target) in items {
        let short = match label {
            "commands" if narrow => "cmds",
            "all sessions" if narrow => "all",
            other => other,
        };
        let width = key.chars().count() + 2 + if short.is_empty() { 0 } else { 1 + short.chars().count() };
        if x.saturating_add(width as u16) > area.x + area.width - 1 {
            break;
        }
        let start = x;
        x = keycap(buf, x, y, key, pal);
        if !short.is_empty() {
            x = put_str(buf, x + 1, y, short.chars().count() as u16, short, pal.line());
        }
        state.add_hit(Rect::new(start, y, x.saturating_sub(start), 1), target);
        x = x.saturating_add(gap);
    }
}

/// Renders the bottom prompt box (`ez ›`) with the dials in its edge when the bar style asks for it.
pub fn draw_prompt(
    buf: &mut Buffer,
    x: u16,
    bottom_y: u16,
    width: u16,
    state: &mut AppState,
    pal: Palette,
    home: bool,
) -> u16 {
    let lines: Vec<&str> = if state.input.is_empty() {
        vec![""]
    } else {
        state.input.split('\n').collect()
    };
    let h = (lines.len() as u16 + 2).min(7);
    let y = bottom_y.saturating_sub(h - 1);
    let needs = state.pending_approval.is_some() || state.member_state == MemberState::NeedsYou;
    let fill_color = if needs { pal.tint(Hue::Acc) } else { pal.s1 };
    let flat = pal.look == Look::Term16;
    let inner = rounded_box(buf, Rect::new(x, y, width, h), pal.fg(pal.acc), pal.ink(), &[], &[]);
    if !flat && inner.width > 0 && inner.height > 0 {
        fill(buf, inner, pal.text().bg(fill_color));
    }
    let surface = if flat { pal.bg } else { fill_color };
    let accent = pal.acc().bg(surface);
    let ink = pal.ink().bg(surface);
    put_str(buf, inner.x + 1, inner.y, 4, "ez ›", accent);
    let (cur_line, cur_col) = cursor_line_col(&state.input, state.input_cursor);
    for (idx, line) in lines.iter().take(usize::from(inner.height)).enumerate() {
        let cy = inner.y + idx as u16;
        if state.input.is_empty() && idx == 0 {
            put_str(buf, inner.x + 6, cy, 1, "▌", accent);
            let ph = if needs {
                "y to allow, or type to reply"
            } else if home && !state.sessions.is_empty() {
                "ask for anything, or press enter to resume the first session"
            } else if state.member_state == MemberState::Idle {
                "ask for anything"
            } else {
                "type to add to the queue"
            };
            put_str(
                buf,
                inner.x + 8,
                cy,
                inner.width.saturating_sub(9),
                ph,
                pal.line().bg(surface),
            );
        } else if idx == cur_line {
            let (before, rest) = line.split_at(crate::store::input_buf::char_to_byte(line, cur_col));
            let room = inner.width.saturating_sub(8);
            let mut cx = put_str(buf, inner.x + 6, cy, room, before, ink);
            cx = put_str(buf, cx, cy, 1, "▌", accent);
            put_str(
                buf,
                cx,
                cy,
                room.saturating_sub(cx.saturating_sub(inner.x + 6)),
                rest,
                ink,
            );
        } else {
            put_str(buf, inner.x + 6, cy, inner.width.saturating_sub(8), line, ink);
        }
    }
    let foot_y = y + h - 1;
    if bar::STYLES.look(&state.styles).in_prompt() && !home {
        let dials = bar::dials(state);
        let segs = bar::dial_words(&dials, " · ", pal);
        let mut cx = x + 2;
        let mut dial_idx = 0usize;
        for (text, style) in segs {
            let len = text.chars().count() as u16;
            if dial_idx > 0 && text == " · " {
                put_str(buf, cx, foot_y, len, &text, style);
                cx += len;
                continue;
            }
            put_str(buf, cx, foot_y, len, &text, style);
            if let Some(dial) = dials.get(dial_idx) {
                state.add_hit(Rect::new(cx, foot_y, len, 1), format!("bar:{}", dial.id));
            }
            cx += len;
            dial_idx += 1;
        }
    }
    h
}

/// Height of the prompt box for the current input.
pub fn prompt_height(state: &AppState) -> u16 {
    let lines = if state.input.is_empty() {
        1
    } else {
        state.input.split('\n').count() as u16
    };
    (lines + 2).min(7)
}

fn short_folder(cwd: &str) -> &str {
    cwd.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(cwd)
}

fn cursor_line_col(text: &str, cursor_chars: usize) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    for ch in text.chars().take(cursor_chars) {
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}
