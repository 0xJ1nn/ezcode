//! Home's centred column: the scene, where you are, the prompt and the session list.

use ez_protocol::SavedSession;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Beam, Travel, clip, put_center, put_right, put_segs, put_str};
use crate::prompt;
use crate::prompt::wrap::cells;
use crate::screens::home_scene::draw_scene;
use crate::screens::session_rows::{Detail, draw_row};
use crate::store::glide::Glide;
use crate::store::{AppState, Screen};
use crate::styles::bar;
use crate::theme::{Hue, Palette};

const HOME_SESSION_ROWS: usize = 6;
/// In a window lower than this, half of the sessions make room for the scene.
const LOW_ROWS: u16 = 34;

/// Draws Home's column; an empty session uses the same column without the sessions list.
pub fn draw_home_column(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette, show_sessions: bool) {
    let width = area.width;
    let height = area.height;
    let narrow = width < 100;
    let mw = width.saturating_sub(4).min(112);
    let mx = area.x + (width.saturating_sub(mw)) / 2;
    let bar_rows = bar::STYLES.look(&state.styles).rows(width);
    let bottom = area.bottom().saturating_sub(1 + bar_rows);
    let sessions: Vec<SavedSession> = if show_sessions {
        let most = if height < LOW_ROWS {
            HOME_SESSION_ROWS / 2
        } else {
            HOME_SESSION_ROWS
        };
        state.sessions.iter().take(most).cloned().collect()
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
    let below = 2 + prompt_h + if sessions.is_empty() { 2 } else { list_h };
    let end_rel = bottom.saturating_sub(area.y);
    // The scene takes every row the rest does not need: two stay free above it and one below.
    let room = Rect::new(
        area.x + 2,
        0,
        width.saturating_sub(4),
        end_rel.saturating_sub(below + 3),
    );
    let scene_rows = state.scene.size(room.width, room.height).1;
    let body = below + if scene_rows == 0 { 0 } else { scene_rows + 1 };
    let mut y = area.y + end_rel.saturating_sub(body).max(2);
    if scene_rows > 0 {
        let place = Rect {
            y,
            height: scene_rows,
            ..room
        };
        draw_scene(buf, place, state, pal);
        y += scene_rows + 1;
    }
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
    let place = Rect::new(mx, y + prompt_h - 1, mw, 1);
    // From here it moves down to the end of the window when a session opens.
    state.glides.put(Glide::PromptLeft, f32::from(place.x));
    state.glides.put(Glide::PromptBottom, f32::from(place.y));
    state.glides.put(Glide::PromptWidth, f32::from(place.width));
    prompt::draw(buf, place.x, place.y, place.width, state, pal, show_sessions);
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
