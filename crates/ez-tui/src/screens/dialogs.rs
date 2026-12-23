//! Dialog overlays: Command palette, Model picker, Login, Sessions, and Rewind.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::filter_commands;
use crate::kit::{Depth, Pane, dim_backdrop, field, put_center, put_right, put_str, select_row};
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

pub(crate) fn center_dialog(buf: &mut Buffer, area: Rect, w: u16, h: u16, title: &str, pal: Palette) -> Rect {
    dim_backdrop(buf, pal);
    let dw = w.min(area.width.saturating_sub(2)).max(16);
    let dh = h.min(area.height.saturating_sub(2)).max(6);
    let x = area.x + area.width.saturating_sub(dw) / 2;
    let y = area.y + area.height.saturating_sub(dh) / 2;
    Pane::new(Hue::Vio, &[(title, pal.ink_bold())])
        .right(&[("esc", pal.ink_bold()), (" close", pal.dim())])
        .depth(Depth::Raised)
        .draw(buf, Rect::new(x, y, dw, dh), pal)
}

/// Renders the searchable Command palette overlay (`^p`).
pub fn draw_palette(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let inner = center_dialog(buf, area, 76, 28, "commands", pal);
    let row = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), 1);
    field(buf, row, &state.query, "type a command", pal);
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
        let label_style = if idx == sel { pal.ink_bold() } else { pal.ink() };
        put_str(
            buf,
            inner.x + 3,
            y,
            inner.width.saturating_sub(18),
            cmd.label,
            label_style,
        );
        put_right(buf, inner.right().saturating_sub(1), y, &[(cmd.key, pal.dim())]);
    }
}
