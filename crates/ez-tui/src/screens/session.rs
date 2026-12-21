//! Adaptive main Session screen: narrow (1-col), medium (2-col), wide (3-col).

use ez_core::Motion;
use ez_motion::ALL;
use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{
    ScrollMetrics, fill, put_center, put_meter, put_right, put_segs, put_str, render_motion_frame, rounded_box,
    scrollbar,
};
use crate::layout::SizeTier;
use crate::screens::header::{draw_header, draw_keys, draw_prompt, spin_glyph};
use crate::screens::transcript_view::draw_transcript;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

const SESSION_KEYS: &[(&str, &str, &str)] = &[
    ("⏎", "send", "key:send"),
    ("esc", "stop", "key:stop"),
    ("⇧⇥", "mode", "header:mode"),
    ("^s", "sessions", "header:folder"),
    ("^p", "commands", "key:palette"),
    ("^f", "find", "key:find"),
    ("?", "keys", "key:keys"),
];

const APPROVAL_KEYS: &[(&str, &str, &str)] = &[
    ("y", "allow once", "key:allow"),
    ("a", "always", "key:always"),
    ("n", "no", "key:deny"),
    ("^s", "sessions", "header:folder"),
    ("^p", "commands", "key:palette"),
    ("?", "keys", "key:keys"),
];

const APPROVAL_KEYS_UNTRUSTED: &[(&str, &str, &str)] = &[
    ("y", "allow once", "key:allow"),
    ("n", "no", "key:deny"),
    ("^s", "sessions", "header:folder"),
    ("^p", "commands", "key:palette"),
    ("?", "keys", "key:keys"),
];

/// Renders the adaptive Session workspace at narrow, medium, or wide width.
pub fn draw_session(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = match &state.pending_approval {
        Some(ask) if ask.untrusted => APPROVAL_KEYS_UNTRUSTED,
        Some(_) => APPROVAL_KEYS,
        None => SESSION_KEYS,
    };
    draw_keys(buf, area, keys, state, pal);
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    let left_w = if tier == SizeTier::Wide { 36 } else { 0 };
    let right_w = if tier != SizeTier::Narrow && state.show_sidebar {
        34
    } else {
        0
    };
    let top = area.y + if tier == SizeTier::Wide { 1 } else { 2 };
    if tier != SizeTier::Wide {
        draw_tabs(buf, area.x, area.y + 1, area.width, state, pal);
    }
    if left_w > 0 {
        draw_sessions_rail(buf, Rect::new(area.x, area.y + 1, left_w, area.height - 2), state, pal);
    }
    let mid_x = area.x + left_w;
    let mid_w = area.width.saturating_sub(left_w + right_w);
    let dock_h = if state.queued.is_empty() {
        0
    } else {
        (state.queued.len() as u16 + 2).min(5)
    };
    let prompt_h = (state.input.split('\n').count() as u16 + 2).min(7);
    let trans_h = area.height.saturating_sub(top - area.y + 1 + prompt_h + dock_h);

    let title_text = state.session_title.clone();
    let spin = spin_glyph(state);
    let rlabel = match state.member_state {
        MemberState::Idle => "ready".to_owned(),
        MemberState::Thinking => format!("{spin} thinking"),
        MemberState::Tool => format!("{spin} running tool"),
        MemberState::NeedsYou => "needs you".to_owned(),
    };
    let tbox = Rect::new(mid_x, top, mid_w, trans_h.max(3));
    let inner = rounded_box(
        buf,
        tbox,
        pal.line(),
        pal.ink(),
        &[(&title_text, pal.ink_bold())],
        &[(&rlabel, pal.dim())],
    );
    let mut ty = inner.y;
    if state.find_open {
        put_segs(
            buf,
            inner.x + 1,
            ty,
            inner.width.saturating_sub(2),
            &[
                ("find ", pal.dim()),
                ("▕ ", pal.line()),
                (&state.query, pal.ink_bold()),
                ("▌", pal.acc()),
                (" ▏", pal.line()),
            ],
        );
        ty += 1;
    }
    let body_area = Rect::new(
        inner.x + 1,
        ty,
        inner.width.saturating_sub(2),
        inner.bottom().saturating_sub(ty),
    );
    if state.transcript.is_empty() && state.pending_approval.is_none() {
        let cy = body_area.y + body_area.height / 2;
        let welcome = format!("New session in {}", state.cwd);
        put_center(
            buf,
            body_area.x,
            body_area.width,
            cy.saturating_sub(1),
            &[(&welcome, pal.ink_bold())],
        );
        put_center(
            buf,
            body_area.x,
            body_area.width,
            cy + 1,
            &[
                ("@", pal.ink_bold()),
                (" files   ", pal.dim()),
                ("/", pal.ink_bold()),
                (" commands   ", pal.dim()),
                ("⇧⇥", pal.ink_bold()),
                (" mode", pal.dim()),
            ],
        );
    } else {
        let (total, view, off) = draw_transcript(buf, body_area, state, pal);
        scrollbar(
            buf,
            tbox.right() - 1,
            inner.y,
            inner.height,
            ScrollMetrics { total, view, off },
            pal,
        );
    }
    if let Some(note) = &state.btw_note {
        let msg = format!("/btw: {note}");
        put_str(
            buf,
            inner.x + 1,
            inner.bottom().saturating_sub(1),
            inner.width.saturating_sub(2),
            &msg,
            pal.dim(),
        );
    }
    if right_w > 0 {
        let rx = area.x + area.width - right_w;
        let rtop = if tier == SizeTier::Wide { area.y + 1 } else { area.y + 2 };
        let stage_h = if tier == SizeTier::Wide { 12 } else { 9 }.min(area.height.saturating_sub(8));
        draw_stage_card(buf, Rect::new(rx, rtop, right_w, stage_h), state, pal);
        let side_y = rtop + stage_h;
        let side_h = area.height.saturating_sub(side_y - area.y + 1);
        draw_context_side(buf, Rect::new(rx, side_y, right_w, side_h), state, pal);
    }
    if dock_h > 0 {
        draw_queue_dock(
            buf,
            Rect::new(mid_x, area.bottom() - 1 - prompt_h - dock_h, mid_w, dock_h),
            state,
            pal,
        );
    }
    draw_prompt(buf, mid_x, area.bottom() - 2, mid_w, state, pal);
}

fn draw_tabs(buf: &mut Buffer, x: u16, y: u16, width: u16, state: &mut AppState, pal: Palette) {
    let mut cx = x + 1;
    cx = put_str(buf, cx, y, 24, &state.session_title, pal.ink_bold());
    cx = put_str(buf, cx + 2, y, 1, "+", pal.ink_bold());
    state.add_hit(Rect::new(cx - 1, y, 2, 1), "rail:new");
    put_right(buf, x + width - 1, y, &[("^s", pal.ink_bold()), (" all", pal.dim())]);
}

fn draw_sessions_rail(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let inner = rounded_box(
        buf,
        area,
        pal.line(),
        pal.ink(),
        &[("sessions", pal.ink_bold())],
        &[("^s", pal.ink_bold()), (" all", pal.dim())],
    );
    let mut y = inner.y;
    fill(buf, Rect::new(inner.x, y, inner.width, 1), pal.text().bg(pal.s2));
    put_segs(
        buf,
        inner.x,
        y,
        inner.width.saturating_sub(1),
        &[
            ("›".to_owned(), pal.acc_bold().bg(pal.s2)),
            ("● ".to_owned(), pal.acc().bg(pal.s2)),
            (state.session_title.clone(), pal.ink_bold().bg(pal.s2)),
        ],
    );
    y += 2;
    for (_, title, _, _) in state
        .sessions
        .iter()
        .filter(|(_, title, _, _)| title != &state.session_title)
        .take(inner.height.saturating_sub(4) as usize)
    {
        put_str(buf, inner.x + 2, y, inner.width.saturating_sub(3), title, pal.dim());
        y += 1;
    }
    let ny = inner.bottom().saturating_sub(1);
    put_segs(
        buf,
        inner.x + 1,
        ny,
        inner.width.saturating_sub(2),
        &[("+", pal.ink_bold()), (" new session  ^n", pal.dim())],
    );
    state.add_hit(Rect::new(inner.x + 1, ny, inner.width.saturating_sub(2), 1), "rail:new");
}

fn draw_stage_card(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let (status, hue) = match state.member_state {
        MemberState::Idle => ("ready", Hue::Line),
        MemberState::Thinking => ("thinking", Hue::Vio),
        MemberState::Tool => ("running tool", Hue::Ok),
        MemberState::NeedsYou => ("needs you", Hue::Acc),
    };
    let active = !matches!(state.member_state, MemberState::Idle);
    let edge = if active { pal.hue_color(hue) } else { pal.rule };
    let word_style = if active {
        pal.fg(pal.hue_color(hue)).add_modifier(Modifier::BOLD)
    } else {
        pal.dim()
    };
    let inner = rounded_box(
        buf,
        area,
        pal.fg(edge),
        pal.ink(),
        &[("crew", pal.dim()), (" · ", pal.line()), (status, word_style)],
        &[],
    );
    let t = if state.motion == Motion::Full {
        state.tick_ms
    } else {
        1500
    };
    let loader = ALL.get(state.stage_loader).unwrap_or(&ALL[1]);
    let frame = (loader.frame)(t, inner.width, inner.height.saturating_sub(1));
    render_motion_frame(buf, inner.x, inner.y, &frame, pal);
    let cost = format!("${:.2}", state.cost_usd);
    let tokens = format!("{} tok", state.usage.input_tokens + state.usage.output_tokens);
    put_center(
        buf,
        inner.x,
        inner.width,
        inner.bottom().saturating_sub(1),
        &[
            (tokens.as_str(), pal.dim()),
            (" · ", pal.line()),
            (cost.as_str(), pal.dim()),
        ],
    );
}

fn draw_context_side(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let inner = rounded_box(
        buf,
        area,
        pal.line(),
        pal.ink(),
        &[("context", pal.ink_bold())],
        &[("× hide", pal.dim())],
    );
    state.add_hit(Rect::new(area.right().saturating_sub(9), area.y, 8, 1), "side:toggle");
    let mut y = inner.y;
    let bar_w = usize::from(inner.width.saturating_sub(8)).min(14);
    let mut cx = put_str(buf, inner.x + 1, y, 1, "▕", pal.line());
    cx = put_meter(buf, cx, y, f64::from(state.context_percent) / 100.0, bar_w, pal);
    let pct = format!(" {}%", state.context_percent);
    put_str(buf, cx, y, inner.right().saturating_sub(cx), &pct, pal.ink_bold());
    y += 2;
    let cache = state.usage.cache_read_tokens;
    let cache_line = format!("cache read: {cache}");
    put_str(
        buf,
        inner.x + 1,
        y,
        inner.width.saturating_sub(2),
        &cache_line,
        pal.dim(),
    );
    y += 2;
    put_str(
        buf,
        inner.x + 1,
        y,
        inner.width.saturating_sub(2),
        "model",
        pal.ink_bold(),
    );
    y += 1;
    let model = format!("{}/{}", state.model.provider, state.model.id);
    put_str(buf, inner.x + 1, y, inner.width.saturating_sub(2), &model, pal.dim());
}

fn draw_queue_dock(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let inner = rounded_box(buf, area, pal.line(), pal.ink(), &[("queued", pal.ink_bold())], &[]);
    for (idx, item) in state.queued.iter().take(usize::from(inner.height)).enumerate() {
        let label = format!("{}  {item}", idx + 1);
        put_str(
            buf,
            inner.x + 1,
            inner.y + idx as u16,
            inner.width.saturating_sub(2),
            &label,
            pal.ink(),
        );
    }
}
