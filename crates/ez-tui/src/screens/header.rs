//! Shared header bar, footer key bar, and prompt box matching `brand/tui/src/parts.js`.

use ez_core::{Look, Motion, PermissionMode};
use ez_motion::loaders::braille;
use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{fill, keycap, put_right, put_segs, put_str, rounded_box};
use crate::layout::SizeTier;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// Returns the active braille spinner glyph or a quiet dot when motion is off.
pub fn spin_glyph(state: &AppState) -> String {
    if state.motion == Motion::Off {
        "·".to_owned()
    } else {
        braille::glyph(state.tick_ms).to_string()
    }
}

/// Renders the single-row top header as chips and registers its click hit targets.
pub fn draw_header(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    fill(buf, Rect::new(area.x, area.y, area.width, 1), pal.ink());
    let running = matches!(state.member_state, MemberState::Thinking | MemberState::Tool);
    let tint_acc = pal.tint(Hue::Acc);
    let mut x = area.x;
    let logo_start = x;
    x = put_str(buf, x, area.y, 2, " ›", pal.acc_bold().bg(tint_acc));
    x = put_str(buf, x, area.y, 2, "ez", pal.ink_bold().bg(tint_acc));
    if running {
        x = put_str(buf, x, area.y, 1, "▌", pal.acc().bg(tint_acc));
    } else {
        x = put_str(buf, x, area.y, 1, " ", pal.text().bg(tint_acc));
    }
    state.add_hit(
        Rect::new(logo_start, area.y, x.saturating_sub(logo_start), 1),
        "header:logo",
    );
    x += 1;
    x = draw_folder_chip(buf, x, area.y, state, tier, pal);
    x += 1;
    x = draw_crew_dial(buf, x, area.y, state, running, pal);
    draw_mode_dial(buf, x, area.y, state, pal);
    let right = right_chips(state, tier, running, pal);
    put_right(buf, area.x + area.width, area.y, &right);
    let rw = right.iter().map(|(t, _)| t.chars().count()).sum::<usize>() as u16;
    let rx = (area.x + area.width).saturating_sub(rw);
    state.add_hit(Rect::new(rx, area.y, rw, 1), "header:ctx");
}

fn draw_folder_chip(buf: &mut Buffer, x: u16, y: u16, state: &mut AppState, tier: SizeTier, pal: Palette) -> u16 {
    let folder = if tier == SizeTier::Narrow {
        short_folder(&state.cwd).to_owned()
    } else {
        state.cwd.clone()
    };
    let text = format!(" {folder} ");
    let mut cx = put_str(buf, x, y, text.chars().count() as u16, &text, pal.text().bg(pal.s2));
    let branch = format!("{} ", state.branch);
    cx = put_str(buf, cx, y, branch.chars().count() as u16, &branch, pal.vio().bg(pal.s2));
    state.add_hit(Rect::new(x, y, cx.saturating_sub(x), 1), "header:folder");
    cx
}

fn draw_crew_dial(buf: &mut Buffer, x: u16, y: u16, state: &mut AppState, running: bool, pal: Palette) -> u16 {
    let s1 = pal.s1;
    let start = x;
    let mut cx = put_str(buf, x, y, 1, " ", pal.text().bg(s1));
    if running {
        let spin = spin_glyph(state);
        let text = format!("{spin} ");
        cx = put_str(buf, cx, y, 3, &text, pal.acc().bg(s1));
    } else {
        cx = put_str(buf, cx, y, 2, "● ", pal.acc().bg(s1));
    }
    cx = put_str(buf, cx, y, 4, "Solo", pal.ink().bg(s1));
    cx = put_str(buf, cx, y, 3, " ▾ ", pal.line().bg(s1));
    state.add_hit(Rect::new(start, y, cx.saturating_sub(start), 1), "header:crew");
    cx + 1
}

fn draw_mode_dial(buf: &mut Buffer, x: u16, y: u16, state: &mut AppState, pal: Palette) -> u16 {
    let s1 = pal.s1;
    let mode = match state.permission_mode {
        PermissionMode::Ask => "Ask",
        PermissionMode::Build => "Build",
    };
    let start = x;
    let mut cx = put_str(buf, x, y, 1, " ", pal.text().bg(s1));
    cx = put_str(buf, cx, y, mode.chars().count() as u16, mode, pal.ink().bg(s1));
    cx = put_str(buf, cx, y, 3, " ▾ ", pal.line().bg(s1));
    state.add_hit(Rect::new(start, y, cx.saturating_sub(start), 1), "header:mode");
    cx + 1
}

fn right_chips(state: &AppState, tier: SizeTier, running: bool, pal: Palette) -> Vec<(String, Style)> {
    let s1 = pal.s1;
    let mut right: Vec<(String, Style)> = Vec::new();
    let gap = (" ".to_owned(), pal.text());
    if tier == SizeTier::Narrow && running {
        let word = match state.member_state {
            MemberState::Thinking => "thinking",
            MemberState::Tool => "running tool",
            _ => "ready",
        };
        let spin = spin_glyph(state);
        let hue = match state.member_state {
            MemberState::Thinking => Hue::Vio,
            MemberState::Tool => Hue::Ok,
            MemberState::NeedsYou => Hue::Acc,
            MemberState::Idle => Hue::Line,
        };
        right.push((format!(" {spin} {word} "), pal.fg(pal.hue_color(hue)).bg(s1)));
        right.push(gap.clone());
    }
    if tier != SizeTier::Narrow {
        right.push((" — tok/s ".to_owned(), pal.warn().bg(s1)));
        right.push(gap.clone());
    }
    right.push((format!(" ${:.2} ", state.cost_usd), pal.ok().bg(s1)));
    let needs = state.pending_approval.is_some() || state.member_state == MemberState::NeedsYou;
    if needs {
        right.push(gap);
        let label = if tier == SizeTier::Narrow {
            " ● 1 ".to_owned()
        } else {
            " ● 1 needs you ".to_owned()
        };
        right.push((label, pal.acc_rev().add_modifier(Modifier::BOLD)));
    }
    right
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

/// Renders the bottom prompt box (`ez ›`) with mode/model footer hints.
pub fn draw_prompt(buf: &mut Buffer, x: u16, bottom_y: u16, width: u16, state: &AppState, pal: Palette) -> u16 {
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
            } else if state.member_state == MemberState::Idle {
                "ask, or / for commands"
            } else {
                "type to queue the next prompt"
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
    let mode = match state.permission_mode {
        PermissionMode::Ask => "Ask",
        PermissionMode::Build => "Build",
    };
    let mut left: Vec<(String, Style)> = vec![
        (" ".to_owned(), pal.text()),
        ("Solo".to_owned(), pal.dim()),
        (" · ".to_owned(), pal.line()),
        (mode.to_owned(), pal.dim()),
    ];
    if width >= 70 {
        left.push((" · ".to_owned(), pal.line()));
        left.push((state.model.id.clone(), pal.dim()));
    }
    left.push((" ".to_owned(), pal.text()));
    put_segs(buf, x + 2, foot_y, width.saturating_sub(4), &left);
    let hint = if needs {
        ("y", " allow")
    } else if state.member_state == MemberState::Idle {
        ("⏎", " send")
    } else {
        ("⏎", " queue")
    };
    let hint_segs = [
        (" ".to_owned(), pal.text()),
        (hint.0.to_owned(), pal.key()),
        (hint.1.to_owned(), pal.line()),
        (" ".to_owned(), pal.text()),
    ];
    put_right(buf, x + width - 2, foot_y, &hint_segs);
    h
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
