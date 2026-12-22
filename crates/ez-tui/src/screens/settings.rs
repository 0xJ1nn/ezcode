//! Settings: every choice on one screen, applied as it is changed.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fill, put_str, rounded_box};
use crate::preferences::PREFERENCES;
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::styles::{ELEMENTS, Element};
use crate::theme::Palette;

/// Renders live Settings editing for look, motion, layout, mouse, timestamps, permissions and element styles.
pub fn draw_settings(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[
            ("↑↓", "move", "key:move"),
            ("tab", "change", "key:change"),
            ("esc", "back", "key:back"),
        ],
        state,
        pal,
    );
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("settings", pal.ink_bold())],
        &[("~/.config/ezcode/config.jsonc", pal.dim())],
    );
    state.selected = state.selected.min(PREFERENCES.len() + ELEMENTS.len() - 1);
    for (idx, preference) in PREFERENCES.iter().enumerate() {
        let y = inner.y + 1 + idx as u16;
        let (k, v) = (preference.name, (preference.value)(state));
        let sel = idx == state.selected;
        if sel {
            fill(buf, Rect::new(inner.x, y, inner.width, 1), pal.text().bg(pal.s2));
            put_str(buf, inner.x + 1, y, 1, "›", pal.acc_bold().bg(pal.s2));
        }
        let base = if sel { pal.ink().bg(pal.s2) } else { pal.ink() };
        put_str(
            buf,
            inner.x + 3,
            y,
            16,
            k,
            if sel {
                base.add_modifier(ratatui::style::Modifier::BOLD)
            } else {
                base
            },
        );
        put_str(
            buf,
            inner.x + 21,
            y,
            inner.width.saturating_sub(24),
            v,
            if sel { pal.acc().bg(pal.s2) } else { pal.acc() },
        );
    }
    let mut y = inner.y + PREFERENCES.len() as u16 + 2;
    put_str(buf, inner.x + 2, y, 16, "styles", pal.ink_bold());
    y += 1;
    for (index, element) in ELEMENTS.iter().enumerate() {
        if y >= inner.bottom() {
            break;
        }
        y = draw_element_choice(buf, inner, y, (index, *element), state, pal) + 1;
    }
}

/// One element's row in Settings: its name and its styles, wrapped to the pane. The selected element also says
/// what its chosen style is good for. Returns the last row used.
fn draw_element_choice(
    buf: &mut Buffer,
    inner: Rect,
    top: u16,
    (index, element): (usize, &dyn Element),
    state: &mut AppState,
    pal: Palette,
) -> u16 {
    let selected = state.selected == PREFERENCES.len() + index;
    let options = element.options();
    let chosen = element.chosen(&state.styles);
    let left = inner.x + 18;
    let (mut x, mut y) = (left, top);
    if selected {
        put_str(buf, inner.x + 1, y, 1, "›", pal.acc_bold());
    }
    let name = if selected { pal.ink_bold() } else { pal.ink() };
    put_str(buf, inner.x + 3, y, 14, element.name(), name);
    for (position, (label, _)) in options.iter().enumerate() {
        let text = format!(" {label} ");
        let width = text.chars().count() as u16;
        if x + width >= inner.right() && y + 1 < inner.bottom() {
            x = left;
            y += 1;
        }
        let style = if position == chosen {
            pal.ink_rev().add_modifier(ratatui::style::Modifier::BOLD)
        } else {
            pal.dim()
        };
        put_str(buf, x, y, width, &text, style);
        state.add_hit(Rect::new(x, y, width, 1), format!("style:{index}:{position}"));
        x += width;
    }
    if selected
        && y + 1 < inner.bottom()
        && let Some((_, note)) = options.get(chosen)
    {
        y += 1;
        put_str(
            buf,
            left + 1,
            y,
            inner.right().saturating_sub(left + 1),
            note,
            pal.dim(),
        );
    }
    y
}
