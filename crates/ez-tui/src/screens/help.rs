//! The Help screen: commands with descriptions and the common shortcuts.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::commands::{CommandSpec, filter_commands};
use crate::kit::{Depth, Pane, clip, dim_backdrop, field, fill, pad, put_center, put_segs, put_str};
use crate::prompt::wrap::cells;
use crate::screens::scroll_page;
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "typing",
        &[
            ("⏎", "send"),
            ("⇧⏎", "new line"),
            ("↑ ↓", "earlier prompts"),
            ("tab", "complete a command or a file name"),
            ("^a / ^e", "start or end of the line"),
            ("^w", "delete the word before"),
            ("^u", "clear the line"),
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
            ("alt+q", "queue actions: steer, edit, drop"),
        ],
    ),
    (
        "sessions",
        &[
            ("^p", "command palette"),
            ("^n", "new session"),
            ("^s", "sessions"),
            ("^f", "find in session"),
            ("alt+left", "previous tab"),
            ("alt+right", "next tab"),
            ("alt+w", "close tab"),
            ("alt+h", "home"),
        ],
    ),
    (
        "views",
        &[
            ("alt+b", "left panel"),
            ("alt+s", "right panel"),
            ("alt+x", "context"),
            ("alt+u", "usage"),
            ("alt+v", "review changes"),
            ("alt+k", "commit"),
            ("alt+c", "compact context"),
        ],
    ),
    (
        "models and setup",
        &[
            ("alt+p / F2", "models"),
            ("alt+l", "log in to a provider"),
            ("alt+t", "thinking effort"),
            ("alt+g", "loader gallery"),
            ("alt+,", "settings"),
            ("alt+o", "setup"),
            ("alt+d", "doctor"),
            ("F1 / ?", "help"),
        ],
    ),
    (
        "starting a prompt with",
        &[("/", "commands"), ("@", "a file"), ("!", "a shell command of yours")],
    ),
    (
        "leaving",
        &[
            ("^c", "clear, stop, or twice to leave"),
            ("esc", "close a dialog, or go back"),
        ],
    ),
];

/// Renders the Help dialog with Commands and Shortcuts tabs.
pub fn draw_help(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    dim_backdrop(buf, pal);
    let bw = 120_u16.min(area.width.saturating_sub(2)).max(24);
    let bh = 34_u16.min(area.height.saturating_sub(2)).max(10);
    let bx = area.x + area.width.saturating_sub(bw) / 2;
    let by = area.y + area.height.saturating_sub(bh) / 2;
    if bx < area.x + 2 {
        // The edges of the screen behind would touch the dialog's own edge.
        fill(buf, Rect::new(area.x, by, area.width, bh), pal.canvas());
    }
    let inner = Pane::new(Hue::Vio, &[("help", pal.ink_bold())])
        .right(&[("esc", pal.ink_bold()), (" close", pal.dim())])
        .depth(Depth::Raised)
        .draw(buf, Rect::new(bx, by, bw, bh), pal);
    let d = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), inner.height);
    let tab = state.tab % 2;
    let mut tx = d.x;
    for (idx, label) in [" Commands ", " Shortcuts "].iter().enumerate() {
        let style = if idx == tab {
            pal.ink_rev().add_modifier(Modifier::BOLD)
        } else {
            pal.dim()
        };
        let width = cells(label) as u16;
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
        draw_shortcuts(buf, d, state, pal);
    }
}

fn draw_commands(buf: &mut Buffer, d: Rect, state: &mut AppState, pal: Palette) {
    let field_w = 44u16.min(d.width);
    let fy = d.y + 3;
    field(
        buf,
        Rect::new(d.x, fy, field_w, 1),
        &state.query,
        "search commands",
        pal,
    );
    let list = filter_commands(&state.query);
    if list.is_empty() {
        state.page_scroll = 0;
        let msg = format!("No command matches “{}”.", state.query);
        put_center(buf, d.x, d.width, d.y + 9, &[(&msg, pal.ink())]);
        return;
    }
    let rows = d.height.saturating_sub(7) as usize;
    if rows == 0 {
        return;
    }
    let two = d.width > 80 && list.len() <= rows * 2;
    if two {
        state.page_scroll = 0;
        draw_command_columns(buf, d, &list, rows, pal);
        return;
    }
    let off = state.page_scroll.min(list.len().saturating_sub(rows));
    state.page_scroll = off;
    let names = list.iter().map(|cmd| cells(name(cmd))).max().unwrap_or(0) + 1;
    let keys = list.iter().map(|cmd| cells(cmd.key)).max().unwrap_or(0) + 1;
    for (row, cmd) in list.iter().skip(off).take(rows).enumerate() {
        let cy = d.y + 5 + row as u16;
        if cy >= d.bottom() {
            break;
        }
        put_command(buf, Rect::new(d.x, cy, d.width, 1), cmd, names, keys, pal);
    }
    draw_more(buf, d, off, rows, list.len(), pal);
}

fn draw_command_columns(buf: &mut Buffer, d: Rect, list: &[&CommandSpec], rows: usize, pal: Palette) {
    let per = rows.min(list.len().div_ceil(2)).max(1);
    let cw = d.width / 2 - 1;
    let names = list.iter().map(|cmd| cells(name(cmd))).max().unwrap_or(0) + 1;
    let keys = list.iter().map(|cmd| cells(cmd.key)).max().unwrap_or(0) + 1;
    for (idx, cmd) in list.iter().take(per * 2).enumerate() {
        let cx = d.x + (idx / per) as u16 * (cw + 2);
        let cy = d.y + 5 + (idx % per) as u16;
        if cy >= d.y + d.height {
            break;
        }
        put_command(buf, Rect::new(cx, cy, cw, 1), cmd, names, keys, pal);
    }
}

fn put_command(buf: &mut Buffer, area: Rect, cmd: &CommandSpec, names: usize, keys: usize, pal: Palette) {
    let room = usize::from(area.width).saturating_sub(names + keys);
    let description = clip(cmd.description, room);
    put_segs(
        buf,
        area.x,
        area.y,
        area.width,
        &[
            (pad(name(cmd), names), pal.cyan()),
            (pad(cmd.key, keys), pal.dim()),
            (description, pal.text()),
        ],
    );
}

fn draw_more(buf: &mut Buffer, d: Rect, off: usize, rows: usize, total: usize, pal: Palette) {
    if let Some(more) = scroll_page::more_label(off, rows, total) {
        put_str(buf, d.x, d.bottom() - 1, d.width, &more, pal.dim());
    }
}

/// What to type for a command, or what it is called when it has no slash name.
fn name(cmd: &CommandSpec) -> &'static str {
    if cmd.slash.is_empty() { cmd.label } else { cmd.slash }
}

enum ShortcutRow {
    Heading(&'static str),
    Item(&'static str, &'static str),
}

fn shortcut_rows() -> Vec<ShortcutRow> {
    let mut rows = Vec::new();
    for (index, (heading, items)) in SHORTCUTS.iter().enumerate() {
        if index > 0 {
            rows.push(ShortcutRow::Heading(""));
        }
        rows.push(ShortcutRow::Heading(heading));
        for (key, text) in *items {
            rows.push(ShortcutRow::Item(key, text));
        }
    }
    rows
}

fn draw_shortcuts(buf: &mut Buffer, d: Rect, state: &mut AppState, pal: Palette) {
    let rows = shortcut_rows();
    let view = d.height.saturating_sub(4) as usize;
    if view == 0 {
        return;
    }
    let keys = SHORTCUTS
        .iter()
        .flat_map(|(_, items)| items.iter())
        .map(|(key, _)| cells(key))
        .max()
        .unwrap_or(0)
        + 2;
    if d.width > 80 && rows.len() <= view * 2 {
        state.page_scroll = 0;
        let per = view.min(rows.len().div_ceil(2)).max(1);
        let cw = d.width / 2 - 1;
        for (idx, line) in rows.iter().take(per * 2).enumerate() {
            let cx = d.x + (idx / per) as u16 * (cw + 2);
            let cy = d.y + 3 + (idx % per) as u16;
            draw_shortcut_row(buf, cx, cy, cw, line, keys, pal);
        }
        return;
    }
    let off = state.page_scroll.min(rows.len().saturating_sub(view));
    state.page_scroll = off;
    for (row, line) in rows.iter().skip(off).take(view).enumerate() {
        let y = d.y + 3 + row as u16;
        draw_shortcut_row(buf, d.x, y, d.width, line, keys, pal);
    }
    let footer = Rect::new(d.x, d.y, d.width, d.height);
    draw_more(buf, footer, off, view, rows.len(), pal);
}

fn draw_shortcut_row(buf: &mut Buffer, x: u16, y: u16, width: u16, line: &ShortcutRow, keys: usize, pal: Palette) {
    match line {
        ShortcutRow::Heading("") => {}
        ShortcutRow::Heading(heading) => {
            put_str(buf, x, y, width, heading, pal.dim());
        }
        ShortcutRow::Item(key, text) => {
            put_segs(
                buf,
                x,
                y,
                width,
                &[(pad(key, keys), pal.ink_bold()), ((*text).to_owned(), pal.text())],
            );
        }
    }
}
