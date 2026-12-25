//! What fills the model's context, largest first.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{
    Pane, button, facts, fmt_percent, fmt_short, put_center, put_gauge, put_right, put_segs, put_str, wash, wrap_text,
};
use crate::screens::context_parts::{Part, files_read, parts};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::{Hue, Palette, mix};

const COMPACT: &str = "ctx:compact";

/// Renders the context screen: how full it is, what fills it, and a way to make room.
pub fn draw_context(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [("c", "compact", COMPACT), ("esc", "back", "key:back")];
    draw_keys(buf, area, &keys, state, pal);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    let used = state.view.context_tokens;
    if used == 0 {
        let inner = Pane::new(Hue::Acc, &[("context", pal.ink_bold())]).draw(buf, page, pal);
        let y = inner.y + inner.height / 2;
        put_center(buf, inner.x, inner.width, y, &[("Nothing in it yet.", pal.ink())]);
        return;
    }
    let parts = parts(state);
    let narrow = page.width < 100 || page.height < 24;
    let whole = Rect {
        height: if narrow { 6 } else { 8 },
        ..page
    };
    draw_whole(buf, whole, &parts, state, pal);
    let rest = Rect::new(page.x, whole.bottom(), page.width, page.height - whole.height);
    if narrow {
        draw_parts(
            buf,
            Rect {
                height: rest.height.saturating_sub(1),
                ..rest
            },
            &parts,
            pal,
        );
        compact_button(buf, (rest.x + 1, rest.bottom() - 1), state, pal);
        return;
    }
    let side = Rect::new(rest.right() - 42, rest.y, 42, rest.height);
    draw_parts(
        buf,
        Rect {
            width: rest.width - 42,
            ..rest
        },
        &parts,
        pal,
    );
    let files = files_read(state);
    let files_h = if files.is_empty() {
        0
    } else {
        files.len().min(6) as u16 * 2 + 3
    };
    if files_h > 0 {
        draw_files(
            buf,
            Rect {
                height: files_h,
                ..side
            },
            &files,
            pal,
        );
    }
    let room = Rect::new(side.x, side.y + files_h, side.width, side.height - files_h);
    draw_room(buf, room, state, pal);
}

/// Everything in it as one bar, each part in its colour.
fn draw_whole(buf: &mut Buffer, area: Rect, parts: &[Part], state: &AppState, pal: Palette) {
    let used = state.view.context_tokens;
    let window = state.context_window();
    let about = match window {
        Some(window) => format!(" {} of {}", fmt_short(used), fmt_short(window)),
        None => format!(" {}", fmt_short(used)),
    };
    let title = [("context", pal.ink_bold()), (about.as_str(), pal.dim())];
    let right = [(state.model_name(), pal.cyan())];
    let inner = Pane::new(Hue::Acc, &title).right(&right).draw(buf, area, pal);
    let mut words = vec![(fmt_short(used), pal.ink_bold())];
    match (state.context_share(), window) {
        (Some(share), Some(window)) => {
            words.push((format!("  {} full", fmt_percent(share)), pal.text()));
            words.push((format!("   {} free", fmt_short(window.saturating_sub(used))), pal.dim()));
        }
        (_, None) => words.push(("  window not known".to_owned(), pal.dim())),
        _ => {}
    }
    put_segs(buf, inner.x + 1, inner.y, inner.width, &words);
    let bar = Rect::new(
        inner.x + 1,
        inner.y + 2,
        inner.width.saturating_sub(2),
        inner.height.saturating_sub(3),
    );
    let track = if pal.is_lit() {
        pal.glow(Hue::Acc, 0.12)
    } else {
        pal.rule
    };
    fill_cells(buf, bar, if pal.is_lit() { '█' } else { '░' }, |_| track);
    let Some(window) = window else {
        return;
    };
    let whole = window.max(used).max(1);
    let mut x = bar.x;
    for part in parts {
        let cells = (part.tokens as f64 / whole as f64 * f64::from(bar.width)).round() as u16;
        let cells = cells.max(1).min(bar.right().saturating_sub(x));
        // A cell of the track between two parts keeps them apart.
        let shown = if cells > 2 { cells - 1 } else { cells };
        let own = pal.hue_color(part.hue);
        fill_cells(buf, Rect { x, width: shown, ..bar }, '█', |at| {
            if pal.is_lit() {
                mix(own, pal.bg, 0.1 + 0.35 * at)
            } else {
                own
            }
        });
        x += cells;
    }
}

/// Fills cells with `glyph`. `color` gets how far along each cell is, 0 to 1.
fn fill_cells(buf: &mut Buffer, area: Rect, glyph: char, color: impl Fn(f32) -> ratatui::style::Color) {
    for x in area.left()..area.right() {
        let at = f32::from(x - area.x) / f32::from(area.width.max(1));
        for y in area.top()..area.bottom() {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_char(glyph).fg = color(at);
            }
        }
    }
}

fn draw_parts(buf: &mut Buffer, area: Rect, parts: &[Part], pal: Palette) {
    let title = [("what is in it", pal.ink_bold())];
    let right = [("about, in tokens", pal.dim())];
    let inner = Pane::new(Hue::Vio, &title).right(&right).draw(buf, area, pal);
    let count = parts.len() as u16;
    let step = [3, 2].into_iter().find(|step| count * step < inner.height).unwrap_or(1);
    let largest = parts.iter().map(|part| part.tokens).max().unwrap_or(1).max(1);
    let top = inner.y + u16::from(step > 1);
    for (index, (part, y)) in parts.iter().zip((top..).step_by(usize::from(step))).enumerate() {
        if y >= inner.bottom() {
            break;
        }
        if index == 0 {
            let row = Rect::new(inner.x, y, inner.width, step.min(2));
            wash(buf, row, (part.hue, 0.3), (Hue::Vio, 0.1), pal);
        }
        let ink = if index == 0 { pal.ink_bold() } else { pal.text() };
        let name = [("■ ", pal.fg(pal.hue_color(part.hue))), (part.name, ink)];
        put_segs(buf, inner.x + 1, y, 18, &name);
        if step > 1 {
            put_str(
                buf,
                inner.x + 3,
                y + 1,
                inner.width.saturating_sub(4),
                &part.detail,
                pal.dim(),
            );
        }
        let cells = inner.width.saturating_sub(30);
        let share = part.tokens as f64 / largest as f64;
        put_gauge(buf, (inner.x + 18, y), share, cells, &[part.hue, Hue::Vio], pal);
        put_right(buf, inner.right() - 1, y, &[(fmt_short(part.tokens), pal.ink_bold())]);
    }
}

fn draw_files(buf: &mut Buffer, area: Rect, files: &[(String, u64)], pal: Palette) {
    let inner = Pane::new(Hue::Ok, &[("files read", pal.ink_bold())]).draw(buf, area, pal);
    let largest = files.first().map_or(1, |(_, tokens)| *tokens).max(1);
    let names = inner.width / 2;
    for ((path, tokens), y) in files.iter().zip((inner.y + 1..inner.bottom()).step_by(2)) {
        let name = crate::screens::diff::path_end(path, usize::from(names.saturating_sub(2)));
        put_str(buf, inner.x + 1, y, names, &name, pal.cyan());
        let share = *tokens as f64 / largest as f64;
        let cells = inner.width.saturating_sub(names + 9);
        put_gauge(buf, (inner.x + 1 + names, y), share, cells, &[Hue::Ok, Hue::Cyan], pal);
        put_right(buf, inner.right() - 1, y, &[(fmt_short(*tokens), pal.ink_bold())]);
    }
}

fn draw_room(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let inner = Pane::new(Hue::Acc, &[("make room", pal.ink_bold())]).draw(buf, area, pal);
    let width = inner.width.saturating_sub(2);
    let text = "Compacting asks the model for a summary and goes on from there. The transcript stays on screen.";
    let mut y = inner.y + 1;
    for line in wrap_text(text, usize::from(width)) {
        if y >= inner.bottom() {
            return;
        }
        put_str(buf, inner.x + 1, y, width, &line, pal.text());
        y += 1;
    }
    if let Some(share) = state.context_share()
        && y + 1 < inner.bottom()
    {
        let row = Rect::new(inner.x + 1, y + 1, width, 1);
        let now = vec![(fmt_percent(share), pal.ink_bold())];
        facts(buf, row, &[("now", now)], Hue::Acc, pal);
        let hues = [Hue::Acc, Hue::Vio, Hue::Rose];
        put_gauge(buf, (inner.x + 11, y + 1), share, width.saturating_sub(10), &hues, pal);
        y += 2;
    }
    if y + 1 < inner.bottom() {
        compact_button(buf, (inner.x + 1, y + 1), state, pal);
    }
}

fn compact_button(buf: &mut Buffer, at: (u16, u16), state: &mut AppState, pal: Palette) {
    let end = button(buf, at.0, at.1, "c", "compact into a summary", true, pal);
    state.add_hit(Rect::new(at.0, at.1, end.saturating_sub(at.0), 1), COMPACT);
}
