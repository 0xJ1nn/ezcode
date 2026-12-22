//! Intro, Quick start, Onboarding (7 steps), and Home screens.

use ez_motion::loaders::raised;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{button, put_center, put_right, put_segs, put_str, render_motion_frame, rounded_box};
use crate::modes;
use crate::prompt;
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::styles::{DrawCtx, bar};
use crate::theme::{Palette, look_label};

const STEPS: [&str; 7] = ["Look", "Model", "Permissions", "Motion", "Folder", "Import", "Ready"];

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
            ("c", "customize", "key:setup"),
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
    let ready = format!("ez is ready in {}", state.view.cwd);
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
        put_str(buf, mx + 16, y, mw.saturating_sub(18), v, pal.ink());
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

/// Renders the 7-step Onboarding screen (`ez setup`).
pub fn draw_onboarding(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let step = state.tab.min(6);
    put_segs(
        buf,
        area.x + 1,
        area.y,
        16,
        &[("›", pal.acc()), ("ez", pal.ink_bold()), (" setup", pal.dim())],
    );
    let counter = format!("{} of 7", step + 1);
    put_right(buf, area.x + area.width - 1, area.y, &[(&counter, pal.dim())]);
    draw_keys(
        buf,
        area,
        &[
            ("⏎", "next", "key:next"),
            ("esc", "back", "key:back"),
            ("↑↓", "choose", "key:choose"),
            ("^c", "quit", "key:quit"),
        ],
        state,
        pal,
    );
    let (title, body, opts): (&str, &str, &[&str]) = match step {
        0 => (
            "How should ez look?",
            "ez dark is dark; ez light is light; ez mono is black and white; 16 colours uses your terminal palette.",
            &["ez dark (default)", "ez light", "ez mono", "16 colours"],
        ),
        1 => (
            "Which model set?",
            "Pick a set; switch model any time mid-session with cache-reset disclosure.",
            &["Best", "Fast and cheap", "Local only", "Pick later"],
        ),
        2 => (
            "What may ez do without asking?",
            "Change this any time from the header dial or Shift+Tab.",
            &["Ask before edits and commands", "Build (ask before commands only)"],
        ),
        3 => (
            "How much motion?",
            "Calm stills the stage object; Off shows status words only.",
            &["Full", "Calm", "Off"],
        ),
        4 => (
            "Trust this folder?",
            "ez reads AGENTS.md or CLAUDE.md, and edits files inside this folder.",
            &["Trust this folder", "Read only for now"],
        ),
        5 => (
            "Import from another tool?",
            "Preview-only scan of existing rules and configs; nothing changes on disk.",
            &["Skip for now", "Review detected files"],
        ),
        _ => (
            "Ready.",
            "Run `ez` in any folder to open the full-screen terminal workspace.",
            &["Open ez"],
        ),
    };
    let lx = area.x + 4;
    put_str(buf, lx, area.y + 3, area.width.saturating_sub(8), title, pal.ink_bold());
    put_str(buf, lx, area.y + 5, area.width.saturating_sub(8), body, pal.dim());
    for (idx, opt) in opts.iter().enumerate() {
        let on = idx == (state.selected % opts.len());
        let y = area.y + 7 + (idx as u16) * 2;
        put_segs(
            buf,
            lx,
            y,
            area.width.saturating_sub(8),
            &[
                (if on { "◉ " } else { "○ " }, if on { pal.acc() } else { pal.dim() }),
                (opt, pal.ink()),
            ],
        );
    }
    if area.width >= 110 {
        let pw = area.width * 38 / 100;
        let px = area.x + area.width - pw - 2;
        let inner = rounded_box(
            buf,
            Rect::new(px, area.y + 2, pw, area.height.saturating_sub(4)),
            pal.line(),
            pal.ink(),
            &[("preview", pal.dim())],
            &[(STEPS[step], pal.dim())],
        );
        let frame = raised::frame(state.tick_ms, inner.width.min(34), inner.height.min(12));
        render_motion_frame(buf, inner.x + 1, inner.y + 1, &frame, pal);
    }
    button(
        buf,
        lx,
        area.y + area.height - 4,
        "⏎",
        if step == 6 { "open ez ›" } else { "next ›" },
        true,
        pal,
    );
}

/// Renders the Home launcher screen with the raised cube, prompt, and sessions list.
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
