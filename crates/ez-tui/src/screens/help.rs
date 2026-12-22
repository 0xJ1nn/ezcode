//! The Help screen: commands with descriptions and the common shortcuts.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::commands::{CommandSpec, filter_commands};
use crate::kit::{dim_backdrop, fill, pad, put_center, put_segs, put_str, rounded_box};
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::Palette;

const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "typing",
        &[
            ("⏎", "send"),
            ("⇧⏎", "new line"),
            ("↑ ↓", "earlier prompts"),
            ("tab", "complete a command"),
        ],
    ),
    (
        "working",
        &[
            ("esc", "stop"),
            ("esc esc", "rewind to a turn"),
            ("⇧⇥", "next mode: Ask, Build, Auto, Bypass"),
            ("alt+⏎", "steer the turn, or queue"),
            ("^g", "steer it now"),
        ],
    ),
    (
        "starting a prompt with",
        &[("/", "commands"), ("@", "a file"), ("!", "a shell command of yours")],
    ),
    ("leaving", &[("^c", "clear, then stop, then quit")]),
];

/// Renders the Help dialog with Commands and Shortcuts tabs.
pub fn draw_help(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    dim_backdrop(buf, pal);
    let bw = 100_u16.min(area.width.saturating_sub(2)).max(24);
    let bh = 34_u16.min(area.height.saturating_sub(2)).max(10);
    let bx = area.x + area.width.saturating_sub(bw) / 2;
    let by = area.y + area.height.saturating_sub(bh) / 2;
    let inner = rounded_box(
        buf,
        Rect::new(bx, by, bw, bh),
        pal.ink(),
        pal.ink(),
        &[("help", pal.ink_bold())],
        &[("esc", pal.ink_bold()), (" close", pal.dim())],
    );
    let d = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), inner.height);
    let tab = state.tab % 2;
    let mut tx = d.x;
    for (idx, label) in [" Commands ", " Shortcuts "].iter().enumerate() {
        let style = if idx == tab {
            pal.ink_rev().add_modifier(Modifier::BOLD)
        } else {
            pal.dim()
        };
        let width = label.chars().count() as u16;
        tx = put_str(buf, tx, d.y + 1, width, label, style);
        state.add_hit(
            Rect::new(tx.saturating_sub(width), d.y + 1, width, 1),
            format!("help:tab:{idx}"),
        );
        tx = tx.saturating_add(1);
    }
    if tab == 0 {
        draw_commands(buf, d, state, pal);
    } else {
        draw_shortcuts(buf, d, pal);
    }
}

fn draw_commands(buf: &mut Buffer, d: Rect, state: &mut AppState, pal: Palette) {
    let field_w = 44u16.min(d.width);
    let fy = d.y + 3;
    if pal.look == ez_core::Look::Term16 {
        put_str(buf, d.x, fy, 1, "▕", pal.line());
        if field_w > 1 {
            put_str(buf, d.x + field_w - 1, fy, 1, "▏", pal.line());
        }
    } else {
        fill(buf, Rect::new(d.x, fy, field_w, 1), pal.text().bg(pal.s3));
    }
    if state.query.is_empty() {
        if field_w > 4 {
            put_str(
                buf,
                d.x + 3,
                fy,
                field_w.saturating_sub(4),
                "search commands",
                pal.dim(),
            );
        }
    } else {
        put_str(buf, d.x + 2, fy, field_w.saturating_sub(4), &state.query, pal.ink());
    }
    let cursor_x = d.x + 2 + state.query.chars().count() as u16;
    if cursor_x < d.x + field_w.saturating_sub(1) {
        put_str(buf, cursor_x, fy, 1, "▌", pal.acc());
    }
    let list = filter_commands(&state.query);
    if list.is_empty() {
        let msg = format!("No command matches “{}”.", state.query);
        put_center(buf, d.x, d.width, d.y + 9, &[(&msg, pal.ink())]);
        return;
    }
    let rows = d.height.saturating_sub(7) as usize;
    if rows == 0 {
        return;
    }
    let two = d.width > 80;
    let per = if two { rows.min(list.len().div_ceil(2)) } else { rows };
    let slots = if two { per * 2 } else { rows };
    let cw = if two { d.width / 2 - 1 } else { d.width };
    let names = list.iter().map(|cmd| name(cmd).chars().count()).max().unwrap_or(0) + 2;
    for (idx, cmd) in list.iter().take(slots).enumerate() {
        let cx = d.x + (idx / per) as u16 * (cw + 2);
        let cy = d.y + 5 + (idx % per) as u16;
        if cy >= d.y + d.height {
            break;
        }
        put_segs(
            buf,
            cx,
            cy,
            cw,
            &[
                (pad(name(cmd), names), pal.cyan()),
                (cmd.description.to_owned(), pal.text()),
            ],
        );
    }
    if !two && list.len() > rows {
        let more = format!("↓ {} more", list.len() - rows);
        put_str(buf, d.x, d.y + d.height - 1, d.width, &more, pal.dim());
    }
}

/// What to type for a command, or what it is called when it has no slash name.
fn name(cmd: &CommandSpec) -> &'static str {
    if cmd.slash.is_empty() { cmd.label } else { cmd.slash }
}

fn draw_shortcuts(buf: &mut Buffer, d: Rect, pal: Palette) {
    let mut y = d.y + 3;
    for (heading, items) in SHORTCUTS {
        put_str(buf, d.x, y, d.width, heading, pal.dim());
        y += 1;
        for (key, text) in *items {
            if y >= d.y + d.height - 1 {
                return;
            }
            put_segs(
                buf,
                d.x,
                y,
                d.width,
                &[(pad(key, 10), pal.ink_bold()), ((*text).to_owned(), pal.text())],
            );
            y += 1;
        }
        y += 1;
    }
}
