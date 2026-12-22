//! Usage, Context, Settings, and Loader gallery screens.

use ez_core::{LayoutMode, Motion, PermissionMode};
use ez_motion::ALL;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{button, fill, put_center, put_meter, put_right, put_segs, put_str, render_motion_frame, rounded_box};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::styles::{ELEMENTS, Element};
use crate::theme::{Palette, look_label};

/// Renders token, cache-hit, and cost usage metrics.
pub fn draw_usage(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(buf, area, &[("esc", "back", "key:back")], state, pal);
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("usage", pal.ink_bold())],
        &[("session", pal.ink_bold())],
    );
    let total_in = state.view.usage.input_tokens;
    let total_out = state.view.usage.output_tokens;
    let cache = state.view.usage.cache_read_tokens;
    let denom = total_in.saturating_add(cache);
    let hit_pct = if denom == 0 {
        0.0
    } else {
        (cache as f64 / denom as f64) * 100.0
    };
    if denom == 0 && total_out == 0 {
        put_center(
            buf,
            inner.x,
            inner.width,
            inner.y + inner.height / 2,
            &[("No usage yet.", pal.ink())],
        );
        return;
    }
    let rows = [
        ("input tokens", format!("{total_in}")),
        ("output tokens", format!("{total_out}")),
        ("cache read", format!("{cache} ({hit_pct:.1}%)")),
        ("estimated cost", format!("${:.4}", state.view.cost_usd)),
        (
            "model",
            format!("{}/{}", state.view.model.provider, state.view.model.id),
        ),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = inner.y + 2 + idx as u16 * 2;
        put_str(buf, inner.x + 2, y, 20, k, pal.dim());
        put_str(buf, inner.x + 24, y, inner.width.saturating_sub(26), v, pal.ink_bold());
    }
}

/// Renders the Context window breakdown and compaction action.
pub fn draw_context(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[("c", "compact", "ctx:compact"), ("esc", "back", "key:back")],
        state,
        pal,
    );
    let pct = format!("{}%", state.view.context_percent);
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("context", pal.ink_bold())],
        &[(&pct, pal.ink())],
    );
    let bar_w = usize::from(inner.width.saturating_sub(14)).min(60);
    let mut cx = put_str(buf, inner.x + 2, inner.y + 2, 1, "▕", pal.line());
    cx = put_meter(
        buf,
        cx,
        inner.y + 2,
        f64::from(state.view.context_percent) / 100.0,
        bar_w,
        pal,
    );
    put_segs(
        buf,
        cx,
        inner.y + 2,
        inner.width.saturating_sub(bar_w as u16 + 4),
        &[("▏ ".to_owned(), pal.line()), (pct.clone(), pal.ink_bold())],
    );
    let parts = [
        ("transcript", format!("{} items", state.view.transcript.len())),
        ("tools", "read, edit, write, search, shell, git, web".to_owned()),
        ("rules", "AGENTS.md".to_owned()),
    ];
    for (idx, (label, detail)) in parts.iter().enumerate() {
        let y = inner.y + 5 + idx as u16 * 2;
        put_str(buf, inner.x + 2, y, 14, label, pal.ink_bold());
        put_str(buf, inner.x + 18, y, inner.width.saturating_sub(20), detail, pal.dim());
    }
    button(
        buf,
        inner.x + 2,
        inner.bottom().saturating_sub(2),
        "c",
        "compact transcript",
        true,
        pal,
    );
}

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
    let rows = [
        ("look", look_label(state.look)),
        (
            "motion",
            match state.motion {
                Motion::Full => "Full",
                Motion::Calm => "Calm",
                Motion::Off => "Off",
            },
        ),
        (
            "layout",
            match state.layout_mode {
                LayoutMode::Auto => "Auto (compact to wide)",
                LayoutMode::Compact => "Compact",
                LayoutMode::Wide => "Wide",
            },
        ),
        ("mouse", if state.mouse_enabled { "on" } else { "off" }),
        ("timestamps", if state.timestamps { "on" } else { "off" }),
        (
            "permissions",
            match state.view.mode {
                PermissionMode::Ask => "Ask",
                PermissionMode::Build => "Build",
            },
        ),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = inner.y + 2 + idx as u16 * 2;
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
            inner.x + 22,
            y,
            inner.width.saturating_sub(24),
            v,
            if sel { pal.acc().bg(pal.s2) } else { pal.acc() },
        );
    }
    let mut y = inner.y + 14;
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
    let selected = state.selected == 6 + index;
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

/// Renders the Loader gallery previewing registered `ez-motion` animations.
pub fn draw_loaders(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[("↑↓", "move", "key:move"), ("esc", "back", "key:back")],
        state,
        pal,
    );
    let count = format!("{} loaders", ALL.len());
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("loaders", pal.ink_bold())],
        &[(&count, pal.dim())],
    );
    let tw = 34_u16;
    let th = 14_u16;
    let cols = (inner.width / tw).max(1);
    let rows = (inner.height / th).max(1);
    for (idx, loader) in ALL.iter().take(usize::from(cols * rows)).enumerate() {
        let col = (idx as u16) % cols;
        let row = (idx as u16) / cols;
        let x = inner.x + col * tw;
        let y = inner.y + row * th;
        let sel = idx == (state.selected % ALL.len());
        let tile = rounded_box(
            buf,
            Rect::new(x, y, tw.saturating_sub(1), th.saturating_sub(1)),
            if sel { pal.acc() } else { pal.line() },
            pal.ink(),
            &[(loader.label, if sel { pal.acc_bold() } else { pal.ink() })],
            &[],
        );
        let frame = (loader.frame)(state.tick_ms, tile.width.min(30), tile.height.min(11));
        render_motion_frame(buf, tile.x, tile.y, &frame, pal);
        put_right(
            buf,
            tile.right(),
            tile.bottom().saturating_sub(1),
            &[(loader.id, pal.dim())],
        );
    }
}
