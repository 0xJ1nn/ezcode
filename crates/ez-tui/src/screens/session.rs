//! The session: tabs, the conversation on the open canvas, the prompt and the bottom bar.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{ScrollMetrics, put_str, scrollbar};
use crate::prompt;
use crate::prompt::wrap::cells;
use crate::screens::header::draw_header;
use crate::screens::home_column::draw_home_column;
use crate::screens::transcript_view::draw_transcript;
use crate::screens::{find, queue_dock};
use crate::store::glide::{Glide, Way};
use crate::store::{AppState, Screen};
use crate::styles::{DrawCtx, bar, tabs};
use crate::theme::Palette;

/// Cells left free on each side of the conversation.
const MARGIN: u16 = 2;
/// Comfortable reading column width on wide terminals.
const COLUMN_WIDTH: u16 = 112;

/// Centered reading column shared across tabs, transcript, prompt, and bottom bar.
pub(crate) fn reading_column(area: Rect) -> (u16, u16) {
    let width = area.width.saturating_sub(MARGIN * 2).clamp(1, COLUMN_WIDTH);
    let x = area.x + area.width.saturating_sub(width) / 2;
    (x, width)
}

/// Renders the session in a window of any width.
pub fn draw_session(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let tab_rows = tabs::STYLES.look(&state.styles).rows();
    if state.view.transcript.is_empty() && state.view.pending_approval.is_none() {
        let mut body = area;
        if state.sessions_open().count() > 1 {
            draw_tabs(buf, area, state, pal);
            body = Rect {
                y: area.y + 1 + tab_rows,
                height: area.height.saturating_sub(1 + tab_rows),
                ..area
            };
        }
        draw_home_column(buf, body, state, pal, false);
        bar::draw(&mut ctx(buf, area, state, pal), state, area);
        return;
    }
    draw_tabs(buf, area, state, pal);
    let (col_x, col_w) = reading_column(area);
    let bar_rows = bar::STYLES.look(&state.styles).rows(col_w);
    let prompt_bottom = area.bottom().saturating_sub(1 + bar_rows);
    let prompt_h = prompt::height(state, col_w, area.height);
    let dock_h = queue_dock::height(state);
    let dock_y = prompt_bottom.saturating_sub(prompt_h.saturating_sub(1) + dock_h);
    // One row stays free under the tabs, which draw their line in it, and one over the prompt.
    let top = area.y + 2 + tab_rows;
    let body = Rect::new(col_x, top, col_w, dock_y.saturating_sub(top + 1).max(1));
    draw_body(buf, body, state, pal);
    if dock_h > 0 {
        let dock = Rect::new(body.x, dock_y, body.width, dock_h);
        queue_dock::draw(buf, dock, state, pal);
    }
    let mut place = |what, to| state.glides.to(what, Way::cell(to)).round() as u16;
    let left = place(Glide::PromptLeft, col_x);
    let bottom = place(Glide::PromptBottom, prompt_bottom);
    let width = place(Glide::PromptWidth, col_w);
    prompt::draw(buf, left, bottom, width, state, pal, false);
    let mut ctx = ctx(buf, area, state, pal);
    let free = bar::draw(&mut ctx, state, area);
    bar::status::draw(&mut ctx, state, free);
}

/// The conversation, with the search over it and the way back to its end under it.
fn draw_body(buf: &mut Buffer, body: Rect, state: &mut AppState, pal: Palette) {
    let find_row = Rect { height: 1, ..body };
    let found = u16::from(state.find.is_some());
    let text = Rect {
        y: body.y + found,
        height: body.height.saturating_sub(found),
        ..body
    };
    let (total, view, off) = draw_transcript(buf, text, state, pal);
    if let Some(find) = &state.find {
        // Drawn after the transcript, which counts the matches.
        find::draw_box(buf, find_row, find, pal);
    }
    if state.view.scroll > 0 {
        let metrics = ScrollMetrics { total, view, off };
        scrollbar(
            buf,
            buf.area.right().saturating_sub(1),
            body.y,
            body.height,
            metrics,
            pal,
        );
        let label = " ↓ jump to latest ";
        let len = cells(label) as u16;
        let x = body.x + body.width.saturating_sub(len) / 2;
        put_str(buf, x, body.bottom(), len, label, pal.ink_rev());
        state.add_hit(Rect::new(x, body.bottom(), len, 1), "key:latest");
    }
}

/// Draws what the dialog sits over, where nothing of it can be clicked.
pub(crate) fn draw_behind(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    if state.back.contains(&Screen::Onboarding) {
        crate::screens::onboarding::draw_onboarding(buf, area, state, pal);
    } else if state.back.first() == Some(&Screen::Home) {
        crate::screens::home::draw_home(buf, area, state, pal);
    } else {
        draw_session(buf, area, state, pal);
    }
    state.hits.clear();
}

fn draw_tabs(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let (col_x, col_w) = reading_column(area);
    let mut ctx = ctx(buf, area, state, pal);
    tabs::draw(&mut ctx, state, col_x, area.y + 1, col_w);
}

fn ctx<'a>(buf: &'a mut Buffer, area: Rect, state: &AppState, pal: Palette) -> DrawCtx<'a> {
    DrawCtx {
        buf,
        pal,
        width: area.width,
        tick_ms: state.tick_ms,
        motion: state.motion,
    }
}
