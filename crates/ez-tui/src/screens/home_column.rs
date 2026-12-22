//! Home's centred column: the object, where you are, the prompt and the session list.

use ez_core::Motion;
use ez_motion::loaders::raised;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fill, put_center, put_right, put_segs, put_str, render_motion_frame};
use crate::screens::header::{draw_prompt, prompt_height};
use crate::store::AppState;
use crate::styles::bar;
use crate::theme::Palette;

/// Draws Home's column; an empty session uses the same column without the sessions list.
pub fn draw_home_column(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette, show_sessions: bool) {
    let width = area.width;
    let height = area.height;
    let narrow = width < 100;
    let mw = width.saturating_sub(4).min(96);
    let mx = area.x + (width.saturating_sub(mw)) / 2;
    let bar_rows = bar::STYLES.look(&state.styles).rows(width);
    let bottom = area.bottom().saturating_sub(1 + bar_rows);
    let sessions: Vec<(String, String, String, u64)> = if show_sessions {
        state.sessions.iter().take(6).cloned().collect()
    } else {
        Vec::new()
    };
    let prompt_h = prompt_height(state);
    let list_h = if sessions.is_empty() {
        0
    } else {
        sessions.len() as u16 + 3
    };
    let max_oh = if narrow { 6 } else { 13 };
    let min_oh = if narrow { 5 } else { 7 };
    let avail = height.saturating_sub(prompt_h + list_h + 13);
    let oh = min_oh.max(avail.min(max_oh));
    let body = oh + 3 + prompt_h + if sessions.is_empty() { 2 } else { list_h };
    let end_rel = bottom.saturating_sub(area.y);
    let mut y = area.y + end_rel.saturating_sub(body).max(2);
    let ow = ((f32::from(oh) * 2.2).round() as u16).min(width);
    let ox = area.x + (width.saturating_sub(ow)) / 2;
    let t = if state.motion == Motion::Full {
        state.tick_ms
    } else {
        1500
    };
    let frame = raised::frame(t, ow, oh);
    render_motion_frame(buf, ox, y, &frame, pal);
    y += oh + 1;
    let meta = [
        (state.cwd.clone(), pal.dim()),
        (" · ".to_owned(), pal.line()),
        (state.branch.clone(), pal.dim()),
        (" · ".to_owned(), pal.line()),
        (state.model.id.clone(), pal.dim()),
    ];
    let meta_len: u16 = meta.iter().map(|(t, _)| t.chars().count() as u16).sum();
    let meta_x = area.x + (width.saturating_sub(meta_len)) / 2;
    put_segs(buf, meta_x, y, width, &meta);
    state.add_hit(Rect::new(meta_x, y, meta_len, 1), "header:folder");
    y += 2;
    draw_prompt(buf, mx, y + prompt_h - 1, mw, state, pal, true);
    y += prompt_h + 1;
    if sessions.is_empty() {
        if show_sessions {
            put_center(
                buf,
                area.x,
                width,
                y,
                &[("No sessions yet. Type what you want to build.", pal.dim())],
            );
        }
        return;
    }
    put_str(buf, mx + 2, y, 16, "sessions", pal.ink_bold());
    put_right(
        buf,
        mx + mw - 2,
        y,
        &[(
            "all sessions",
            pal.dim().add_modifier(ratatui::style::Modifier::UNDERLINED),
        )],
    );
    y += 1;
    let room = bottom.saturating_sub(y) as usize;
    for (idx, (id, title, model, turns)) in sessions.iter().take(room).enumerate() {
        let row_y = y + idx as u16;
        let sel = idx == state.selected;
        if sel {
            fill(buf, Rect::new(mx, row_y, mw, 1), pal.text().bg(pal.s2));
            put_str(buf, mx + 1, row_y, 1, "›", pal.acc_bold().bg(pal.s2));
        } else {
            put_str(buf, mx + 1, row_y, 1, " ", pal.text());
        }
        let mark_style = if sel { pal.acc().bg(pal.s2) } else { pal.line() };
        put_str(buf, mx + 2, row_y, 2, "· ", mark_style);
        let title_style = if idx == 0 {
            if sel { pal.ink_bold().bg(pal.s2) } else { pal.ink_bold() }
        } else if sel {
            pal.text().bg(pal.s2)
        } else {
            pal.text()
        };
        put_str(buf, mx + 4, row_y, mw.saturating_sub(30), title, title_style);
        let meta = format!("{turns} turns · {model}");
        let meta_style = if sel { pal.dim().bg(pal.s2) } else { pal.dim() };
        put_right(buf, mx + mw - 2, row_y, &[(&meta, meta_style)]);
        state.add_hit(Rect::new(mx, row_y, mw, 1), format!("home:session:{id}"));
    }
}
