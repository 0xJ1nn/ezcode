//! Dialog overlays: Command palette, Model picker, Login, Sessions, and Rewind.

use ez_models::Catalog;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::filter_commands;
use crate::input::actions::PROVIDERS;
use crate::kit::{button, dim_backdrop, put_center, put_right, put_segs, put_str, rounded_box, select_row};
use crate::screens::header::{draw_header, draw_keys};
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

/// Renders the Model picker dialog (`alt+p` / `F2`) with sets, models, and providers tabs.
pub fn draw_models(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let tab = state.tab % 3;
    let tabs = ["sets", "models", "providers"];
    let title = format!("model › {}", tabs[tab]);
    let inner = center_dialog(buf, area, 108, 28, &title, pal);
    let mut tx = inner.x + 1;
    for (idx, label) in tabs.iter().enumerate() {
        let style = if idx == tab { pal.ink_rev() } else { pal.dim() };
        let text = format!(" {label} ");
        tx = put_str(buf, tx, inner.y, 14, &text, style);
        if idx < 2 {
            tx = put_str(buf, tx, inner.y, 1, "│", pal.line());
        }
    }
    let mut y = inner.y + 2;
    if tab == 0 {
        put_str(buf, inner.x + 3, y, 22, "set", pal.dim());
        put_str(buf, inner.x + 26, y, 36, "primary", pal.dim());
        put_right(buf, inner.right().saturating_sub(1), y, &[("notes", pal.dim())]);
        y += 1;
        for (idx, set) in Catalog::default_sets().iter().enumerate() {
            let sel = idx == state.selected;
            if sel {
                select_row(buf, inner.x + 1, y, inner.width.saturating_sub(1), pal);
            }
            let is_cur = set.primary == state.view.model;
            let primary = format!("{}/{}", set.primary.provider, set.primary.id);
            let label_style = if sel { pal.ink_bold().bg(pal.s2) } else { pal.ink() };
            let dim_style = if sel { pal.dim().bg(pal.s2) } else { pal.dim() };
            put_str(buf, inner.x + 3, y, 22, &set.label, label_style);
            put_str(
                buf,
                inner.x + 26,
                y,
                inner.width.saturating_sub(42),
                &primary,
                dim_style,
            );
            if is_cur {
                let style = if sel { pal.acc().bg(pal.s2) } else { pal.acc() };
                put_right(buf, inner.right().saturating_sub(1), y, &[("current", style)]);
            } else if set.label == "Local only" {
                put_right(buf, inner.right().saturating_sub(1), y, &[("local", dim_style)]);
            }
            y += 1;
        }
        put_str(
            buf,
            inner.x + 3,
            y + 2,
            inner.width.saturating_sub(6),
            "Local only runs on your machine; nothing leaves it.",
            pal.dim(),
        );
    } else if tab == 1 {
        put_str(buf, inner.x + 3, y, 26, "model", pal.dim());
        put_str(buf, inner.x + 30, y, 14, "provider", pal.dim());
        put_right(
            buf,
            inner.right().saturating_sub(1),
            y,
            &[("per 1M in / out", pal.dim())],
        );
        y += 1;
        for (idx, entry) in state.catalog.entries.values().enumerate() {
            if y >= inner.bottom().saturating_sub(2) {
                break;
            }
            let sel = idx == state.selected;
            if sel {
                select_row(buf, inner.x + 1, y, inner.width.saturating_sub(1), pal);
            }
            let price = match (entry.input_per_million, entry.output_per_million) {
                (Some(inp), Some(out)) => format!("${inp:.2} / ${out:.2}"),
                _ if entry.local => "local".to_owned(),
                _ => "provider".to_owned(),
            };
            let id_style = if sel { pal.ink_bold().bg(pal.s2) } else { pal.ink() };
            let dim_style = if sel { pal.dim().bg(pal.s2) } else { pal.dim() };
            put_str(buf, inner.x + 3, y, 26, &entry.id, id_style);
            put_str(buf, inner.x + 30, y, 14, &entry.provider, dim_style);
            put_right(buf, inner.right().saturating_sub(1), y, &[(&price, dim_style)]);
            y += 1;
        }
    } else {
        for (idx, (name, how)) in [
            ("anthropic", "ANTHROPIC_API_KEY / keychain"),
            ("openai", "OPENAI_API_KEY / keychain"),
            ("openrouter", "OPENROUTER_API_KEY / keychain"),
            ("google", "GEMINI_API_KEY / keychain"),
            ("deepseek", "DEEPSEEK_API_KEY / keychain"),
            ("ollama", "localhost:11434 (local)"),
        ]
        .iter()
        .enumerate()
        {
            if y >= inner.bottom().saturating_sub(2) {
                break;
            }
            let sel = idx == state.selected;
            if sel {
                select_row(buf, inner.x + 1, y, inner.width.saturating_sub(1), pal);
            }
            let name_style = if sel { pal.ink().bg(pal.s2) } else { pal.ink() };
            let how_style = if sel { pal.dim().bg(pal.s2) } else { pal.dim() };
            put_str(buf, inner.x + 3, y, 16, name, name_style);
            put_str(buf, inner.x + 20, y, inner.width.saturating_sub(22), how, how_style);
            y += 1;
        }
    }
    let bx = button(
        buf,
        inner.x + 1,
        inner.bottom().saturating_sub(2),
        "⏎",
        "use",
        true,
        pal,
    ) + 2;
    put_segs(
        buf,
        bx,
        inner.bottom().saturating_sub(2),
        inner.width.saturating_sub(bx - inner.x),
        &[
            ("↑↓", pal.ink_bold()),
            (" move  ", pal.dim()),
            ("tab", pal.ink_bold()),
            (" sets · models · providers", pal.dim()),
        ],
    );
}

/// Renders the Provider Login screen backed by the OS keychain.
pub fn draw_login(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[
            ("⏎", "sign in", "key:signin"),
            ("k", "add key", "key:addkey"),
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
        &[("providers", pal.ink_bold())],
        &[],
    );
    put_str(
        buf,
        inner.x + 2,
        inner.y + 1,
        inner.width.saturating_sub(4),
        "Keys are stored in the OS keychain and never displayed again.",
        pal.dim(),
    );
    for (idx, (name, auth)) in PROVIDERS.iter().enumerate() {
        let y = inner.y + 3 + idx as u16;
        if y >= inner.bottom().saturating_sub(2) {
            break;
        }
        let sel = idx == (state.selected % PROVIDERS.len());
        if sel {
            select_row(buf, inner.x + 1, y, inner.width.saturating_sub(1), pal);
        }
        let name_style = if sel { pal.ink_bold().bg(pal.s2) } else { pal.ink() };
        let auth_style = if sel { pal.dim().bg(pal.s2) } else { pal.dim() };
        put_str(buf, inner.x + 3, y, 16, name, name_style);
        put_str(buf, inner.x + 20, y, 26, auth, auth_style);
    }
    if state.login_editing {
        let masked = "•".repeat(state.login_input.chars().count());
        let provider = PROVIDERS[state.selected % PROVIDERS.len()].0;
        let prompt_y = inner.bottom().saturating_sub(2);
        let label = format!("{provider} key: ");
        put_segs(
            buf,
            inner.x + 2,
            prompt_y,
            inner.width.saturating_sub(4),
            &[
                (label.as_str(), pal.ink_bold()),
                ("▕ ", pal.line()),
                (masked.as_str(), pal.ink()),
                ("▌ ▏", pal.acc()),
            ],
        );
    }
}
