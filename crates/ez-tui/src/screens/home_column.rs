//! Home's centred column: the object, where you are, the prompt and the session list.

use ez_core::Motion;
use ez_motion::loaders::raised;
use ez_motion::{Frame, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Beam, Travel, clip, put_center, put_right, put_segs, put_str, render_motion_frame};
use crate::prompt;
use crate::prompt::wrap::cells;
use crate::screens::session_rows::{Detail, draw_row};
use crate::store::{AppState, SavedSession, Screen};
use crate::styles::bar;
use crate::theme::{Hue, Palette, mix, ramp};

const HOME_SESSION_ROWS: usize = 6;

/// Draws Home's column; an empty session uses the same column without the sessions list.
pub fn draw_home_column(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette, show_sessions: bool) {
    let width = area.width;
    let height = area.height;
    let narrow = width < 100;
    let mw = width.saturating_sub(4).min(96);
    let mx = area.x + (width.saturating_sub(mw)) / 2;
    let bar_rows = bar::STYLES.look(&state.styles).rows(width);
    let bottom = area.bottom().saturating_sub(1 + bar_rows);
    let sessions: Vec<SavedSession> = if show_sessions {
        state.sessions.iter().take(HOME_SESSION_ROWS).cloned().collect()
    } else {
        Vec::new()
    };
    state.home_rows = 0;
    let prompt_h = prompt::height(state, mw, height);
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
    draw_object(buf, Rect::new(ox, y, ow, oh), &frame, state, pal);
    y += oh + 1;
    let mut meta = vec![(state.view.cwd.clone(), pal.dim())];
    for part in [state.view.branch.clone(), Some(state.model_name().to_owned())]
        .into_iter()
        .flatten()
    {
        meta.push((" · ".to_owned(), pal.line()));
        meta.push((part, pal.dim()));
    }
    let meta_len: usize = meta.iter().map(|(t, _)| cells(t)).sum();
    let meta_x = if meta_len > usize::from(width) {
        let joined: String = meta.iter().map(|(text, _)| text.as_str()).collect();
        put_segs(buf, area.x, y, width, &[(clip(&joined, usize::from(width)), pal.dim())]);
        area.x
    } else {
        let meta_x = area.x + (width.saturating_sub(meta_len as u16)) / 2;
        put_segs(buf, meta_x, y, width, &meta);
        meta_x
    };
    state.add_hit(
        Rect::new(meta_x, y, meta_len.min(usize::from(width)) as u16, 1),
        "header:folder",
    );
    y += 2;
    prompt::draw(buf, mx, y + prompt_h - 1, mw, state, pal, show_sessions);
    y += prompt_h + 1;
    if sessions.is_empty() {
        if show_sessions && state.sessions_read {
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
    draw_heading(buf, Rect::new(mx, y, mw, 1), pal);
    put_right(
        buf,
        (mx + mw).saturating_sub(2),
        y,
        &[(
            "all sessions",
            pal.dim().add_modifier(ratatui::style::Modifier::UNDERLINED),
        )],
    );
    state.add_hit(Rect::new((mx + mw).saturating_sub(14), y, 12, 1), "header:folder");
    y += 1;
    let room = bottom.saturating_sub(y) as usize;
    let shown = sessions.iter().take(room).count();
    state.home_rows = shown;
    // Behind a dialog the picked row is the dialog's.
    if show_sessions && state.screen == Screen::Home {
        state.selected = state.selected.min(shown.saturating_sub(1));
    }
    let detail = if narrow { Detail::Age } else { Detail::Folder };
    for (idx, saved) in sessions.iter().take(room).enumerate() {
        let row = Rect::new(mx + 1, y + idx as u16, mw.saturating_sub(2), 1);
        draw_row(buf, row, state, saved, detail, idx == state.selected, pal);
        state.add_hit(row, format!("home:session:{}", saved.id));
    }
}

/// How often the light on the object moves on.
const DRIFT_MS: u64 = 300;

/// Draws the object. In a look with light it catches the shell's light: from white at its top to rose, with a slow
/// band of it passing.
fn draw_object(buf: &mut Buffer, area: Rect, frame: &Frame, state: &AppState, pal: Palette) {
    render_motion_frame(buf, area.x, area.y, frame, pal);
    if !pal.is_lit() {
        return;
    }
    let hues = [pal.ink, pal.cyan, pal.vio, pal.rose];
    // The band drifts so slowly that a few steps a second are enough, and each step is a new colour for every cell.
    let drift = (state.tick_ms / DRIFT_MS * DRIFT_MS) as f32 / 1600.0;
    let (wide, high) = (f32::from(area.width.max(1)), f32::from(area.height.max(1)));
    for (row, y) in frame.rows.iter().zip(area.y..) {
        for (cell, x) in row.iter().zip(area.x..) {
            if cell.ch == ' ' || cell.tone == Tone::Accent {
                continue;
            }
            let (across, down) = (f32::from(x - area.x), f32::from(y - area.y));
            let band = if state.motion == Motion::Full {
                0.12 * (drift + across / 9.0).sin()
            } else {
                0.0
            };
            let light = ramp(&hues, down / high * 0.8 + across / wide * 0.2 + band);
            let color = if cell.tone == Tone::Dim {
                mix(pal.bg, light, 0.5)
            } else {
                light
            };
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.fg = color;
            }
        }
    }
}

/// The name of the list on a line that runs from violet to blue.
fn draw_heading(buf: &mut Buffer, row: Rect, pal: Palette) {
    if !pal.is_lit() {
        put_str(buf, row.x + 2, row.y, 16, "sessions", pal.ink_bold());
        return;
    }
    let beam = Beam {
        hues: &[Hue::Vio, Hue::Acc],
        k: 0.3,
        sign: '─',
        travel: Travel::STILL,
    };
    // The end of the row belongs to the link to all sessions.
    beam.draw_over(buf, row.x, row.y, row.width.saturating_sub(16), " ", pal);
    put_str(buf, row.x + 2, row.y, 10, " sessions ", pal.name_tab(Hue::Vio));
}
