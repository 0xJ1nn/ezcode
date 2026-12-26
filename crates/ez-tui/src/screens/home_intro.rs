//! Intro, Quick start and Home screens.

use ez_motion::loaders::raised;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{button, clip, put_center, put_segs, put_str, render_motion_frame};
use crate::modes;
use crate::prompt;
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::styles::{DrawCtx, bar};
use crate::theme::{Palette, look_label};

/// Renders the first-run Intro animation resolving the raised cube and headline.
pub fn draw_intro(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let ow = area.width.saturating_sub(8).min(64);
    let oh = area.height.saturating_sub(9).min(22);
    let ox = area.x + area.width.saturating_sub(ow) / 2;
    let oy = area.y + area.height.saturating_sub(oh + 6) / 2;
    let frame = raised::frame(1800 + state.tick_ms, ow, oh);
    render_motion_frame(buf, ox, oy, &frame, pal);
    let ly = oy + oh + 1;
    put_center(buf, area.x, area.width, ly, &[("›", pal.acc()), ("ez", pal.ink_bold())]);
    put_center(
        buf,
        area.x,
        area.width,
        ly + 2,
        &[("Made in Rust. Fits any size. Checked work.", pal.ink())],
    );
    put_center(
        buf,
        area.x,
        area.width,
        area.y + area.height - 2,
        &[("any key", pal.ink_bold()), (" skip", pal.dim())],
    );
}

/// Renders the default first-run Quick start screen with focused prompt.
pub fn draw_quickstart(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    put_segs(buf, area.x + 1, area.y, 10, &[("›", pal.acc()), ("ez", pal.ink_bold())]);
    draw_keys(
        buf,
        area,
        &[
            ("⏎", "start", "key:start"),
            ("/setup", "customize", "key:setup"),
            ("^c", "quit", "key:quit"),
        ],
        state,
        pal,
    );
    let mw = area.width.saturating_sub(4).min(96);
    let mx = area.x + area.width.saturating_sub(mw) / 2;
    let mut y = if area.width < 100 { area.y + 2 } else { area.y + 3 };
    if area.width >= 100 {
        let frame = raised::frame(state.tick_ms, 26, 8);
        render_motion_frame(buf, area.x + area.width.saturating_sub(26) / 2, y, &frame, pal);
        y += 9;
    }
    let ready = clip(&format!("ez is ready in {}", state.view.cwd), usize::from(area.width));
    put_center(buf, area.x, area.width, y, &[(&ready, pal.ink_bold())]);
    y += 2;
    let model_text = if state.view.model.id.is_empty() {
        "pick a model or a local server".to_owned()
    } else {
        format!("{}/{}", state.view.model.provider, state.view.model.id)
    };
    for (k, v) in [
        ("model", model_text.as_str()),
        ("permissions", modes::spec(state.default_mode).note),
        ("layout", "fits the window"),
        ("look", look_label(state.look)),
    ] {
        put_str(buf, mx + 2, y, 14, k, pal.dim());
        let room = usize::from(mw.saturating_sub(18));
        put_str(buf, mx + 16, y, room as u16, &clip(v, room), pal.ink());
        if k == "model" {
            state.add_hit(Rect::new(mx + 2, y, mw.saturating_sub(4), 1), "bar:model");
        }
        y += 1;
    }
    let prompt_bottom = (y + 4).min(area.y + area.height - 4);
    prompt::draw(buf, mx, prompt_bottom, mw, state, pal, false);
    let row = prompt_bottom + 1;
    let start = button(buf, mx + 2, row, "⏎", "start", true, pal);
    let end = button(buf, start + 2, row, "", "customize", false, pal);
    state.add_hit(Rect::new(mx + 2, row, start - (mx + 2), 1), "key:start");
    state.add_hit(Rect::new(start + 2, row, end - (start + 2), 1), "key:setup");
    put_str(buf, end + 2, row, mw, "or /setup", pal.line());
}

/// Renders the Home launcher screen with the scene of this run, prompt, and sessions list.
pub fn draw_home(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    crate::screens::home_column::draw_home_column(buf, area, state, pal, true);
    let mut ctx = DrawCtx {
        buf,
        pal,
        width: area.width,
        tick_ms: state.tick_ms,
        motion: state.motion,
    };
    bar::draw(&mut ctx, state, area);
}
