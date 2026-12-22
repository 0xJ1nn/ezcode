//! Dialog overlays: Command palette, Model picker, Login, Sessions, and Rewind.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::filter_commands;
use crate::kit::{dim_backdrop, put_center, put_right, put_segs, put_str, rounded_box, select_row};
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::Palette;

pub(crate) fn center_dialog(buf: &mut Buffer, area: Rect, w: u16, h: u16, title: &str, pal: Palette) -> Rect {
    dim_backdrop(buf, pal);
    let dw = w.min(area.width.saturating_sub(2)).max(16);
    let dh = h.min(area.height.saturating_sub(2)).max(6);
    let x = area.x + area.width.saturating_sub(dw) / 2;
    let y = area.y + area.height.saturating_sub(dh) / 2;
    rounded_box(
        buf,
        Rect::new(x, y, dw, dh),
        pal.ink(),
        pal.ink(),
        &[(title, pal.ink_bold())],
        &[("esc", pal.ink_bold()), (" close", pal.dim())],
    )
}

/// Renders the searchable Command palette overlay (`^p`).
pub fn draw_palette(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let inner = center_dialog(buf, area, 76, 28, "commands", pal);
    let ph = if state.query.is_empty() {
        "type a command"
    } else {
        state.query.as_str()
    };
    put_segs(
        buf,
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        &[
            ("▕ ", pal.line()),
            (
                ph,
                if state.query.is_empty() {
                    pal.dim()
                } else {
                    pal.ink_bold()
                },
            ),
            ("▌ ▏", pal.acc()),
        ],
    );
    let cmds = filter_commands(&state.query);
    if cmds.is_empty() {
        put_center(
            buf,
            inner.x,
            inner.width,
            inner.y + 4,
            &[("No matching command.", pal.dim())],
        );
        return;
    }
    let max_rows = inner.height.saturating_sub(3) as usize;
    let sel = state.selected.min(cmds.len().saturating_sub(1));
    for (idx, cmd) in cmds.iter().take(max_rows).enumerate() {
        let y = inner.y + 2 + idx as u16;
        if idx == sel {
            select_row(buf, inner.x + 1, y, inner.width.saturating_sub(1), pal);
        }
        let label_style = if idx == sel {
            pal.ink_bold().bg(pal.s2)
        } else {
            pal.ink()
        };
        let key_style = if idx == sel { pal.dim().bg(pal.s2) } else { pal.dim() };
        put_str(
            buf,
            inner.x + 3,
            y,
            inner.width.saturating_sub(18),
            cmd.label,
            label_style,
        );
        put_right(buf, inner.right().saturating_sub(1), y, &[(cmd.key, key_style)]);
    }
}
