//! Adaptive main Session workspace: tabs, transcript, prompt, bottom bar and inspector.

use ez_core::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, ScrollMetrics, around, fill, frame, put_right, put_str, scrollbar};
use crate::layout::{LEFT_WIDTH, RIGHT_WIDTH, SizeTier};
use crate::prompt;
use crate::prompt::wrap::cells;
use crate::screens::header::{draw_header, draw_session_header};
use crate::screens::home_column::draw_home_column;
use crate::screens::session_rows::{Detail, draw_row};
use crate::screens::transcript_view::draw_transcript;
use crate::screens::{find, inspector, queue_dock};
use crate::store::{AppState, SavedSession, Screen};
use crate::styles::{DrawCtx, bar, tabs};
use crate::theme::{Hue, Palette};

/// Renders the adaptive Session workspace at narrow, medium, or wide width.
pub fn draw_session(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let bar_rows = bar::STYLES.look(&state.styles).rows(area.width);
    if state.view.transcript.is_empty() && state.view.pending_approval.is_none() {
        draw_header(buf, area, state, pal);
        let tab_rows = tabs::STYLES.look(&state.styles).rows();
        let mut body = area;
        if state.sessions_open().count() > 1 {
            let mut ctx = DrawCtx {
                buf,
                pal,
                width: area.width,
                tick_ms: state.tick_ms,
                motion: state.motion,
            };
            tabs::draw(&mut ctx, state, area.x, area.y + 1, area.width);
            // The column leaves its first row to a header; here that is the last row of the tabs.
            body = Rect {
                y: area.y + tab_rows,
                height: area.height.saturating_sub(tab_rows),
                ..area
            };
        }
        draw_home_column(buf, body, state, pal, false);
        draw_bar(buf, area, state, pal);
        return;
    }
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    let shown = state.panels.shown(area.width, tier);
    draw_session_header(buf, area, state, shown, pal);
    let left_w = if shown.0 { LEFT_WIDTH } else { 0 };
    let right_w = if shown.1 { RIGHT_WIDTH } else { 0 };
    let bottom_row = area.bottom().saturating_sub(1 + bar_rows);
    let tab_look = tabs::STYLES.look(&state.styles);
    let tab_rows = tab_look.rows();
    let top = area.y + 1 + tab_rows;
    let side_h = bottom_row.saturating_sub(area.y + 1).saturating_add(1);
    if left_w > 0 {
        draw_earlier(buf, Rect::new(area.x, area.y + 1, left_w, side_h), state, pal);
    }
    let mid_x = area.x + left_w;
    let mid_w = area.width.saturating_sub(left_w + right_w);
    if right_w > 0 {
        inspector::draw(
            buf,
            Rect::new(area.x + area.width - right_w, area.y + 1, right_w, side_h),
            state,
            pal,
        );
    }
    let prompt_h = prompt::height(state, mid_w, area.height);
    let dock_h = queue_dock::height(state);
    let prompt_bottom = bottom_row;
    let prompt_top = prompt_bottom.saturating_sub(prompt_h.saturating_sub(1));
    let dock_y = prompt_top.saturating_sub(dock_h);
    let tbox_h = dock_y.saturating_sub(top).max(3);
    let tbox = Rect::new(mid_x, top, mid_w, tbox_h);
    let tab_edge = match tab_look.edge() {
        tabs::TabEdge::Line => pal.line(),
        tabs::TabEdge::Rule => pal.rule(),
    };
    let turns = state.view.turns().max(1);
    let turn_label = format!("turn {turns}");
    let inner = Rect::new(tbox.x + 1, tbox.y + 1, tbox.width.saturating_sub(2), tbox.height - 2);
    fill(buf, tbox, pal.canvas());
    let hue = state.view.hue();
    frame(buf, tbox, tab_edge);
    let words = [(" ", pal.text()), (turn_label.as_str(), pal.dim()), (" ", pal.text())];
    put_right(buf, tbox.right().saturating_sub(2), tbox.y, &words);
    if let Some(hue) = hue {
        let tick = (state.motion == Motion::Full).then_some(state.tick_ms);
        around(buf, tbox, hue, tick, pal);
    }
    {
        let mut ctx = DrawCtx {
            buf,
            pal,
            width: area.width,
            tick_ms: state.tick_ms,
            motion: state.motion,
        };
        tabs::draw(&mut ctx, state, mid_x, area.y + 1, mid_w);
    }
    let mut ty = inner.y;
    let find_row = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), 1);
    if state.find.is_some() {
        ty += 1;
    }
    let body_area = Rect::new(
        inner.x + 1,
        ty,
        inner.width.saturating_sub(2),
        inner.bottom().saturating_sub(ty),
    );
    let (total, view, off) = draw_transcript(buf, body_area, state, pal);
    if let Some(find) = &state.find {
        // Drawn after the transcript, which counts the matches.
        find::draw_box(buf, find_row, find, pal);
    }
    if state.view.scroll > 0 {
        scrollbar(
            buf,
            tbox.right() - 1,
            inner.y,
            inner.height,
            ScrollMetrics { total, view, off },
            pal,
        );
        let label = " ↓ jump to latest ";
        let len = cells(label) as u16;
        let x = tbox.x + tbox.width.saturating_sub(len) / 2;
        let y = tbox.bottom().saturating_sub(1);
        put_str(buf, x, y, len, label, pal.ink_rev());
        state.add_hit(Rect::new(x, y, len, 1), "key:latest");
    }
    if dock_h > 0 {
        queue_dock::draw(
            buf,
            Rect::new(mid_x + 2, dock_y, mid_w.saturating_sub(4), dock_h),
            state,
            pal,
        );
    }
    prompt::draw(buf, mid_x, prompt_bottom, mid_w, state, pal, false);
    draw_bar(buf, area, state, pal);
}

/// Draws what the dialog sits over, where nothing of it can be clicked.
pub(crate) fn draw_behind(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    if state.back.first() == Some(&Screen::Home) {
        crate::screens::home::draw_home(buf, area, state, pal);
    } else {
        draw_session(buf, area, state, pal);
    }
    state.hits.clear();
}

fn draw_bar(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let mut ctx = DrawCtx {
        buf,
        pal,
        width: area.width,
        tick_ms: state.tick_ms,
        motion: state.motion,
    };
    bar::draw(&mut ctx, state, area);
}

/// The sessions that are not open in a tab, the last used first.
fn draw_earlier(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let earlier: Vec<SavedSession> = state
        .sessions
        .iter()
        .filter(|saved| !state.sessions_open().any(|view| view.id == saved.id))
        .take(usize::from(area.height.saturating_sub(2)))
        .cloned()
        .collect();
    let rows = earlier.len().max(1) as u16;
    let inner = Pane::new(Hue::Vio, &[("earlier", pal.ink_bold())])
        .right(&[("all", pal.dim())])
        .draw(buf, Rect::new(area.x, area.y, area.width, rows + 2), pal);
    state.add_hit(Rect::new(area.right().saturating_sub(6), area.y, 5, 1), "header:folder");
    if earlier.is_empty() {
        put_str(buf, inner.x + 1, inner.y, inner.width, "none yet", pal.dim());
    }
    for (y, saved) in (inner.y..).zip(&earlier) {
        let row = Rect::new(inner.x, y, inner.width, 1);
        draw_row(buf, row, state, saved, Detail::Panel, false, pal);
        state.add_hit(row, format!("home:session:{}", saved.id));
    }
}
