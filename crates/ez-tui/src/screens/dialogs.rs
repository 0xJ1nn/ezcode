//! Dialog overlays: Command palette, Model picker, Login, Sessions, and Rewind.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::commands::{CommandGroup, CommandId, CommandSpec, filter_commands};
use crate::kit::{
    Depth, Pane, ScrollMetrics, dim_backdrop, field, fill, put_center, put_right, put_str, scrollbar, select_row,
};
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

pub(crate) fn center_dialog(
    buf: &mut Buffer,
    area: Rect,
    (w, h): (u16, u16),
    (title, hue): (&str, Hue),
    pal: Palette,
) -> Rect {
    dim_backdrop(buf, pal);
    let dw = w.min(area.width.saturating_sub(2)).max(16);
    let dh = h.min(area.height.saturating_sub(2)).max(6);
    let x = area.x + area.width.saturating_sub(dw) / 2;
    let y = area.y + area.height.saturating_sub(dh) / 2;
    if x < area.x + 2 {
        // The edges of the session would stand right against those of the dialog.
        fill(buf, Rect::new(area.x, y, area.width, dh), pal.canvas());
    }
    Pane::new(hue, &[(title, pal.ink_bold())])
        .right(&[("esc", pal.ink_bold()), (" close", pal.dim())])
        .depth(Depth::Raised)
        .draw(buf, Rect::new(x, y, dw, dh), pal)
}

/// A row of the command list: the name of a group, or a command by its place among the ones found.
enum Row {
    Gap,
    Group(CommandGroup),
    Command(usize),
}

/// The colour of a group's name.
const fn group_hue(group: CommandGroup) -> Hue {
    match group {
        CommandGroup::Recent => Hue::Acc,
        CommandGroup::Session => Hue::Ok,
        CommandGroup::Models => Hue::Cyan,
        CommandGroup::View => Hue::Warn,
        CommandGroup::Ez => Hue::Vio,
    }
}

fn rows(commands: &[&CommandSpec]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut last = None;
    for (index, command) in commands.iter().enumerate() {
        if last != Some(command.group) {
            if last.is_some() {
                rows.push(Row::Gap);
            }
            rows.push(Row::Group(command.group));
            last = Some(command.group);
        }
        rows.push(Row::Command(index));
    }
    rows
}

/// Renders the searchable Command palette overlay (`^p`): every command by group.
pub fn draw_palette(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let inner = center_dialog(buf, area, (76, 30), ("commands", Hue::Vio), pal);
    let row = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), 1);
    field(buf, row, &state.query, "type a command", pal);
    let commands = filter_commands(&state.query);
    if commands.is_empty() {
        let words = [("No matching command.", pal.dim())];
        put_center(buf, inner.x, inner.width, inner.y + 4, &words);
        return;
    }
    state.selected = state.selected.min(commands.len() - 1);
    let rows = rows(&commands);
    let list = Rect::new(inner.x, inner.y + 2, inner.width, inner.height.saturating_sub(2));
    let view = usize::from(list.height).max(1);
    let is_picked = |row: &Row| matches!(row, Row::Command(index) if *index == state.selected);
    let at = rows.iter().position(is_picked).unwrap_or(0);
    // One row of what comes next stays in sight.
    let first = (at + 2).saturating_sub(view).min(rows.len().saturating_sub(view));
    for (row, y) in rows.iter().skip(first).zip(list.y..list.bottom()) {
        match row {
            Row::Gap => {}
            Row::Group(group) => {
                let lit = pal.fg(pal.hue_color(group_hue(*group))).add_modifier(Modifier::BOLD);
                let style = if pal.is_lit() { lit } else { pal.dim() };
                put_str(buf, inner.x + 1, y, inner.width, group.title(), style);
            }
            Row::Command(index) => {
                let command = commands[*index];
                let picked = *index == state.selected;
                let place = Rect::new(inner.x + 1, y, inner.width.saturating_sub(2), 1);
                if picked {
                    select_row(buf, place.x, y, place.width, pal);
                }
                let ink = if picked { pal.ink_bold() } else { pal.ink() };
                put_str(buf, inner.x + 3, y, inner.width.saturating_sub(18), command.label, ink);
                // Shift+tab goes to the next mode, not to a certain one.
                if !matches!(command.id, CommandId::SetMode(_)) {
                    put_right(buf, place.right() - 1, y, &[(command.key, pal.dim())]);
                }
                state.add_hit(place, format!("command:{index}"));
            }
        }
    }
    let metrics = ScrollMetrics {
        total: rows.len(),
        view,
        off: first,
    };
    scrollbar(buf, inner.right(), list.y, list.height, metrics, pal);
}
