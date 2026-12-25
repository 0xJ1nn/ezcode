//! Shared header bar and hint line matching `brand/tui/src/parts.js`.

use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{fill, keycap, put_right, put_segs, put_str, wash};
use crate::layout::SizeTier;
use crate::store::{AppState, TranscriptItem};
use crate::theme::{Hue, Palette};

/// Returns the active braille spinner glyph or a quiet dot when motion is off.
pub fn spin_glyph(state: &AppState) -> String {
    crate::kit::spin_glyph(state.motion, state.tick_ms)
}

/// The header of a session: the same row, with a button for the side panel at each end.
pub fn draw_session_header(buf: &mut Buffer, area: Rect, state: &mut AppState, shown: (bool, bool), pal: Palette) {
    let inner = Rect::new(area.x + 3, area.y, area.width.saturating_sub(6), area.height);
    ground(buf, area, pal);
    draw_words(buf, inner, state, pal);
    let look = |on: bool| if on { pal.ink() } else { pal.line() };
    let right = area.right().saturating_sub(2);
    put_str(buf, area.x + 1, area.y, 1, "◧", look(shown.0));
    put_str(buf, right, area.y, 1, "◨", look(shown.1));
    // Wider than the sign, so it is easy to hit.
    state.add_hit(Rect::new(area.x, area.y, 3, 1), "side:left");
    state.add_hit(Rect::new(inner.right(), area.y, 3, 1), "side:right");
}

/// Renders the single-row top header: brand, folder, branch, errors and needs you.
pub fn draw_header(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    ground(buf, area, pal);
    draw_words(buf, area, state, pal);
}

/// The surface of the top row.
fn ground(buf: &mut Buffer, area: Rect, pal: Palette) {
    let row = Rect::new(area.x, area.y, area.width, 1);
    fill(buf, row, pal.canvas());
    wash(buf, row, (Hue::Acc, 0.2), (Hue::Vio, 0.07), pal);
}

fn draw_words(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    let running = matches!(state.view.member_state, MemberState::Thinking | MemberState::Tool);
    let mut x = area.x + 1;
    let logo_start = x;
    if pal.is_lit() {
        x = put_str(buf, x, area.y, 5, " ›ez ", pal.acc_rev().add_modifier(Modifier::BOLD));
    } else {
        x = put_str(buf, x, area.y, 2, "›", pal.acc_bold());
        x = put_str(buf, x, area.y, 2, "ez", pal.ink_bold());
    }
    x = put_str(buf, x, area.y, 1, if running { "▌" } else { " " }, pal.acc());
    state.add_hit(
        Rect::new(logo_start, area.y, x.saturating_sub(logo_start), 1),
        "header:logo",
    );
    x += 1;
    let folder = if tier == SizeTier::Narrow {
        short_folder(&state.view.cwd).to_owned()
    } else {
        state.view.cwd.clone()
    };
    let fx = x;
    x = put_str(buf, x, area.y, folder.chars().count() as u16, &folder, pal.text());
    state.add_hit(Rect::new(fx, area.y, x.saturating_sub(fx), 1), "header:folder");
    x += 1;
    if let Some(branch) = &state.view.branch {
        put_str(buf, x, area.y, branch.chars().count() as u16, branch, pal.vio());
    }
    draw_right(buf, area, state, pal);
}

fn draw_right(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    const ERROR: &str = " ✗ error ";
    let has_error = matches!(state.view.transcript.last(), Some(TranscriptItem::Error { .. }));
    let needs = state.sessions_open().filter(|open| open.needs_you()).count();
    let needs_label = (needs > 0).then(|| {
        let word = if needs > 1 { "need you" } else { "needs you" };
        format!(" ● {needs} {word} ")
    });
    let error_w = if has_error { ERROR.chars().count() as u16 } else { 0 };
    let gap_w = if has_error { 1 } else { 0 };
    let needs_w = needs_label.as_ref().map_or(0, |label| label.chars().count() as u16);
    let mut right: Vec<(String, Style)> = Vec::new();
    if has_error {
        right.push((
            ERROR.to_owned(),
            pal.err().add_modifier(Modifier::BOLD).bg(pal.tint(Hue::Err)),
        ));
        right.push((" ".to_owned(), pal.text()));
    }
    if let Some(label) = needs_label {
        right.push((label, pal.acc_rev().add_modifier(Modifier::BOLD)));
    }
    let end = area.x + area.width;
    put_right(buf, end, area.y, &right);
    let mut x = end.saturating_sub(error_w + gap_w + needs_w);
    if has_error {
        let target = if state.view.key_error {
            "models:login"
        } else {
            "key:latest"
        };
        state.add_hit(Rect::new(x, area.y, error_w, 1), target);
        x = x.saturating_add(error_w).saturating_add(gap_w);
    }
    if needs > 0 {
        state.add_hit(Rect::new(x, area.y, needs_w, 1), "header:needs");
    }
}

/// Renders at most three plain-word hint keys and a clickable `? help` on the right.
pub fn draw_keys(buf: &mut Buffer, area: Rect, items: &[(&str, &str, &str)], state: &mut AppState, pal: Palette) {
    const PLAIN: &[&str] = &["⏎", "esc", "↑↓", "space", "y", "n"];
    let y = area.y + area.height - 1;
    let ground = Rect::new(area.x, y, area.width, 1);
    fill(buf, ground, pal.canvas());
    wash(buf, ground, (Hue::Acc, 0.14), (Hue::Vio, 0.06), pal);
    let keys_target = crate::commands::COMMANDS
        .iter()
        .find(|cmd| cmd.id == crate::commands::CommandId::Keys)
        .map_or("key:keys", |cmd| cmd.click_target);
    let right_end = area.x + area.width.saturating_sub(1);
    let right_start = right_end.saturating_sub(6);
    put_segs(buf, right_start, y, 6, &[("?", pal.ink_bold()), (" help", pal.dim())]);
    state.add_hit(Rect::new(right_start, y, 6, 1), keys_target);
    let narrow = area.width < 100;
    let mut x = area.x + 1;
    let mut shown = 0usize;
    for &(key, label, target) in items {
        if shown >= 3 || !PLAIN.contains(&key) {
            continue;
        }
        let short = match label {
            "commands" if narrow => "cmds",
            "all sessions" if narrow => "all",
            other => other,
        };
        let width = key.chars().count() + 3 + short.chars().count();
        if x.saturating_add(width as u16) >= right_start {
            break;
        }
        let start = x;
        let after_key = keycap(buf, x, y, key, pal);
        let end = put_str(buf, after_key + 1, y, short.chars().count() as u16, short, pal.dim());
        state.add_hit(Rect::new(start, y, end.saturating_sub(start), 1), target);
        x = end.saturating_add(2);
        shown += 1;
    }
}

fn short_folder(cwd: &str) -> &str {
    cwd.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(cwd)
}
