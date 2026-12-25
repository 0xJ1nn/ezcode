//! Settings: every choice on one screen, applied as it is changed.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{Pane, clip, put_str, select_row, wash};
use crate::preferences::PREFERENCES;
use crate::prompt::wrap::cells;
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::styles::{ELEMENTS, Element};
use crate::theme::{Hue, Palette};

/// Where the values start, from the left edge of the pane.
const VALUES: u16 = 21;

/// Renders the interactive Settings screen.
pub fn draw_settings(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [
        ("↑↓", "move", "key:move"),
        ("tab", "change", "key:change"),
        ("esc", "back", "key:back"),
    ];
    draw_keys(buf, area, &keys, state, pal);
    state.selected = state.selected.min(PREFERENCES.len() + ELEMENTS.len() - 1);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    if page.width >= 120 {
        let left = Rect {
            width: page.width * 9 / 20,
            ..page
        };
        draw_preferences(buf, left, state, pal);
        let right = Rect::new(left.right(), page.y, page.width - left.width, page.height);
        draw_styles(buf, right, state, pal);
        return;
    }
    let above = Rect {
        height: (PREFERENCES.len() as u16 + 2).min(page.height),
        ..page
    };
    draw_preferences(buf, above, state, pal);
    let below = Rect::new(page.x, above.bottom(), page.width, page.height - above.height);
    draw_styles(buf, below, state, pal);
}

fn draw_preferences(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let title = [("settings", pal.ink_bold())];
    let inner = Pane::new(Hue::Vio, &title).draw(buf, area, pal);
    let count = PREFERENCES.len() as u16;
    let step = [3, 2].into_iter().find(|step| count * step < inner.height).unwrap_or(1);
    let top = inner.y + u16::from(step > 1);
    for (index, preference) in PREFERENCES.iter().enumerate() {
        let y = top + index as u16 * step;
        if y >= inner.bottom() {
            break;
        }
        let picked = index == state.selected;
        if picked && step > 1 && pal.is_lit() {
            let row = Rect::new(inner.x, y, inner.width, 2);
            wash(buf, row, (Hue::Acc, 0.32), (Hue::Vio, 0.12), pal);
        }
        if picked && (step == 1 || !pal.is_lit()) {
            select_row(buf, inner.x, y, inner.width, pal);
        }
        let name = if picked { pal.ink_bold() } else { pal.text() };
        put_str(buf, inner.x + 1, y, VALUES - 2, preference.name, name);
        let value = (preference.value)(state);
        let room = inner.width.saturating_sub(VALUES + 1);
        put_str(buf, inner.x + VALUES, y, room, value, pal.acc_bold());
        if step > 1 {
            let room = inner.width.saturating_sub(2);
            let note = clip(preference.note, usize::from(room));
            put_str(buf, inner.x + 1, y + 1, room, &note, pal.dim());
        }
        let row = Rect::new(inner.x, y, inner.width, step.min(2));
        state.add_hit(row, format!("setting:{index}"));
    }
}

fn draw_styles(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    if area.height < 3 {
        return;
    }
    let title = [("styles", pal.ink_bold()), (" how a session is drawn", pal.dim())];
    let inner = Pane::new(Hue::Acc, &title).draw(buf, area, pal);
    let airy = inner.height >= 24;
    let mut y = inner.y + u16::from(airy);
    for (index, element) in ELEMENTS.iter().enumerate() {
        if y >= inner.bottom() {
            return;
        }
        y = draw_element_choice(buf, inner, y, (index, *element), state, pal) + 1 + u16::from(airy);
    }
    draw_written(
        buf,
        Rect::new(inner.x + 1, y, inner.width - 2, inner.bottom().saturating_sub(y)),
        state,
        pal,
    );
}

/// What the choices look like in the config file.
fn draw_written(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let Ok(serde_json::Value::Object(styles)) = serde_json::to_value(&state.styles) else {
        return;
    };
    let height = styles.len() as u16 + 4;
    if area.height < height {
        return;
    }
    let title = [("in your config", pal.ink_bold())];
    let right = [("~/.config/ezcode/config.jsonc", pal.dim())];
    let place = Rect { height, ..area };
    let inner = Pane::new(Hue::Cyan, &title).right(&right).draw(buf, place, pal);
    let last = styles.len();
    let lines = styles.iter().zip(1..).map(|((name, value), at)| {
        let comma = if at == last { "" } else { "," };
        format!("  \"{name}\": {value}{comma}")
    });
    let lines = std::iter::once("\"styles\": {".to_owned()).chain(lines);
    for (line, y) in lines.chain(["}".to_owned()]).zip(inner.y..) {
        let segs = crate::markdown::code_line(&line, 0, pal).split_off(1);
        crate::kit::put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(2), &segs);
    }
}

/// Draws one element's styles as a row of choices and returns the last row used.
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
    let left = inner.x + 16;
    let (mut x, mut y) = (left, top);
    if selected {
        select_row(buf, inner.x, y, inner.width, pal);
    }
    let name = if selected { pal.ink_bold() } else { pal.text() };
    put_str(buf, inner.x + 1, y, 14, element.name(), name);
    for (position, (label, _)) in options.iter().enumerate() {
        let text = format!(" {label} ");
        let width = cells(&text) as u16;
        if x + width >= inner.right() && y + 1 < inner.bottom() {
            x = left;
            y += 1;
        }
        let style = if position == chosen {
            pal.ink_rev().add_modifier(Modifier::BOLD)
        } else {
            pal.dim()
        };
        put_str(buf, x, y, width, &text, style);
        state.add_hit(Rect::new(x, y, width, 1), format!("style:{index}:{position}"));
        x += width;
    }
    if (selected || inner.height >= 24)
        && y + 1 < inner.bottom()
        && let Some((_, note)) = options.get(chosen)
    {
        y += 1;
        let room = inner.right().saturating_sub(left + 1);
        let note = clip(note, usize::from(room));
        put_str(buf, left + 1, y, room, &note, pal.dim());
    }
    y
}
