//! Shared header bar, footer key bar, and prompt box matching `brand/tui/src/parts.js`.

use ez_core::{Motion, PermissionMode};
use ez_motion::loaders::braille;
use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fill, put_right, put_segs, put_str, rounded_box};
use crate::layout::SizeTier;
use crate::store::AppState;
use crate::theme::Palette;

/// Returns the active braille spinner glyph or a quiet dot when motion is off.
pub fn spin_glyph(state: &AppState) -> String {
    if state.motion == Motion::Off {
        "·".to_owned()
    } else {
        braille::glyph(state.tick_ms).to_string()
    }
}

/// Renders the single-row top header bar and registers its click hit targets.
pub fn draw_header(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    fill(buf, Rect::new(area.x, area.y, area.width, 1), pal.ink());
    let mut x = put_str(buf, area.x + 1, area.y, 1, "›", pal.acc());
    x = put_str(buf, x, area.y, 2, "ez", pal.ink_bold());
    state.add_hit(Rect::new(area.x + 1, area.y, 3, 1), "header:logo");
    if state.member_state == MemberState::Thinking || state.member_state == MemberState::Tool {
        put_str(buf, x, area.y, 1, "▌", pal.acc());
    }
    x += 2;
    let folder = if tier == SizeTier::Narrow {
        short_folder(&state.cwd)
    } else {
        state.cwd.as_str()
    };
    let fx = x;
    x = put_str(buf, x, area.y, area.width.saturating_sub(x), folder, pal.ink());
    state.add_hit(Rect::new(fx, area.y, x.saturating_sub(fx), 1), "header:folder");
    x = put_str(buf, x + 1, area.y, 16, &state.branch, pal.dim()) + if tier == SizeTier::Wide { 4 } else { 2 };

    let mode_label = match state.permission_mode {
        PermissionMode::Ask => "Ask",
        PermissionMode::Build => "Build",
    };
    let mx = x;
    x = put_str(buf, x, area.y, 10, "Solo", pal.ink());
    let sep = if tier == SizeTier::Narrow { "·" } else { " · " };
    x = put_str(buf, x, area.y, 4, sep, pal.line());
    let mode_start = x;
    x = put_str(buf, x, area.y, 10, mode_label, pal.ink());
    if tier == SizeTier::Wide {
        x = put_str(buf, x, area.y, 2, " ▾", pal.dim());
    }
    state.add_hit(
        Rect::new(mode_start, area.y, x.saturating_sub(mode_start), 1),
        "header:mode",
    );
    let _ = mx;

    let pct_text = format!("{}%", state.context_percent);
    let mut right: Vec<(&str, ratatui::style::Style)> = Vec::new();
    let model_id = state.model.id.as_str();
    let filled = (usize::from(state.context_percent) + 5) / 10;
    let bar_full = "█".repeat(filled.min(10));
    let bar_empty = "░".repeat(10_usize.saturating_sub(filled.min(10)));
    let ctx_bar_right = format!("{bar_empty}▏");
    let ctx_bar_left = format!("▕{bar_full}");
    let pct_pad = format!(" {pct_text}");
    if tier != SizeTier::Narrow {
        right.push((model_id, pal.ink()));
        right.push(("   ", pal.ink()));
    }
    if tier == SizeTier::Wide {
        right.push(("ctx ", pal.dim()));
        right.push((&ctx_bar_left, pal.ink()));
        right.push((&ctx_bar_right, pal.line()));
        right.push((&pct_pad, pal.ink()));
    } else if tier == SizeTier::Medium {
        right.push(("ctx ", pal.dim()));
        right.push((&pct_text, pal.ink()));
    } else {
        right.push((&pct_text, pal.ink()));
    }
    if state.pending_approval.is_some() {
        right.push(("   ", pal.ink()));
        right.push(("● 1 needs you", pal.acc_bold()));
    }
    put_right(buf, area.x + area.width - 1, area.y, &right);
    let rw = right.iter().map(|(t, _)| t.chars().count()).sum::<usize>() as u16;
    let rx = (area.x + area.width - 1).saturating_sub(rw);
    state.add_hit(Rect::new(rx, area.y, rw, 1), "header:ctx");
}

/// Renders the bottom key bar, shortening labels then dropping trailing items on narrow widths.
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
        let width = key.chars().count() + 1 + short.chars().count();
        if x.saturating_add(width as u16) >= area.x + area.width {
            break;
        }
        let start = x;
        x = put_str(buf, x, y, width as u16, key, pal.ink_bold());
        x = put_str(buf, x + 1, y, short.chars().count() as u16, short, pal.dim());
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
    let mode = match state.permission_mode {
        PermissionMode::Ask => "Ask",
        PermissionMode::Build => "Build",
    };
    let inner = rounded_box(buf, Rect::new(x, y, width, h), pal.line(), pal.ink(), &[], &[]);
    put_str(buf, inner.x + 1, inner.y, 4, "ez ›", pal.acc());
    for (idx, line) in lines.iter().take(usize::from(inner.height)).enumerate() {
        let cy = inner.y + idx as u16;
        if line.is_empty() && idx == 0 {
            put_str(buf, inner.x + 6, cy, 1, "▌", pal.acc());
            let ph = if state.screen == crate::store::Screen::Session && state.pending_approval.is_some() {
                "answer above, or type to reply"
            } else {
                "Ask, or type / for commands"
            };
            put_str(buf, inner.x + 7, cy, inner.width.saturating_sub(8), ph, pal.dim());
        } else {
            let after = put_str(buf, inner.x + 6, cy, inner.width.saturating_sub(8), line, pal.ink());
            if idx + 1 == lines.len() {
                put_str(buf, after, cy, 1, "▌", pal.acc());
            }
        }
    }
    let foot_y = y + h - 1;
    let lfoot: &[(&str, ratatui::style::Style)] = if width < 70 {
        &[(mode, pal.ink()), (" ⇧⇥", pal.dim())]
    } else {
        &[
            (mode, pal.ink()),
            (" · ", pal.line()),
            (state.model.id.as_str(), pal.dim()),
            ("  ⇧⇥", pal.ink_bold()),
            (" mode", pal.dim()),
        ]
    };
    let mut left_segs = Vec::with_capacity(lfoot.len() + 2);
    left_segs.push((" ", pal.line()));
    left_segs.extend_from_slice(lfoot);
    left_segs.push((" ", pal.line()));
    put_segs(buf, x + 2, foot_y, width.saturating_sub(4), &left_segs);
    if width >= 90 {
        put_right(
            buf,
            x + width - 2,
            foot_y,
            &[
                (" ", pal.line()),
                ("⇧⏎", pal.ink_bold()),
                ("/", pal.dim()),
                ("^j", pal.ink_bold()),
                (" new line  ", pal.dim()),
                ("@", pal.ink_bold()),
                (" files  ", pal.dim()),
                ("!", pal.ink_bold()),
                (" shell  ", pal.dim()),
                ("/", pal.ink_bold()),
                (" commands ", pal.dim()),
            ],
        );
    } else if width >= 70 {
        put_right(buf, x + width - 2, foot_y, &[(" @ files  / commands ", pal.dim())]);
    }
    h
}

fn short_folder(cwd: &str) -> &str {
    cwd.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(cwd)
}
