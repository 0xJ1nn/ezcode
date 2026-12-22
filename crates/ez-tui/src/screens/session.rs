//! Adaptive main Session workspace: tabs, transcript, prompt, bottom bar and inspector.

use ez_protocol::MemberState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{ScrollMetrics, fill, fmt_short, put_meter, put_segs, put_str, rounded_box, scrollbar};
use crate::layout::SizeTier;
use crate::prompt;
use crate::screens::header::draw_header;
use crate::screens::home_column::draw_home_column;
use crate::screens::transcript_view::draw_transcript;
use crate::store::{AppState, TranscriptItem};
use crate::styles::{DrawCtx, bar, tabs};
use crate::theme::{Hue, Palette};

/// Renders the adaptive Session workspace at narrow, medium, or wide width.
pub fn draw_session(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let bar_rows = bar::STYLES.look(&state.styles).rows(area.width);
    if state.transcript.is_empty() && state.pending_approval.is_none() {
        draw_home_column(buf, area, state, pal, false);
        draw_bar(buf, area, state, pal);
        return;
    }
    let tier = SizeTier::resolve(area.width, state.layout_mode);
    let left_w = if tier == SizeTier::Wide && state.show_sidebar {
        27
    } else {
        0
    };
    let right_w = if tier != SizeTier::Narrow && state.show_sidebar {
        31
    } else {
        0
    };
    let bottom_row = area.bottom().saturating_sub(1 + bar_rows);
    let tab_look = tabs::STYLES.look(&state.styles);
    let tab_rows = tab_look.rows();
    let top = area.y + 1 + tab_rows;
    let side_h = bottom_row.saturating_sub(area.y + 1).saturating_add(1);
    if left_w > 0 {
        draw_sessions_rail(buf, Rect::new(area.x, area.y + 1, left_w, side_h), state, pal);
    }
    let mid_x = area.x + left_w;
    let mid_w = area.width.saturating_sub(left_w + right_w);
    if right_w > 0 {
        draw_inspector(
            buf,
            Rect::new(area.x + area.width - right_w, area.y + 1, right_w, side_h),
            state,
            pal,
        );
    }
    let prompt_h = prompt::height(state, mid_w, area.height);
    let dock_h = if state.queued.is_empty() {
        0
    } else {
        (state.queued.len() as u16 + 2).min(5)
    };
    let prompt_bottom = bottom_row;
    let prompt_top = prompt_bottom.saturating_sub(prompt_h.saturating_sub(1));
    let dock_y = prompt_top.saturating_sub(dock_h);
    let tbox_h = dock_y.saturating_sub(top).max(3);
    let tbox = Rect::new(mid_x, top, mid_w, tbox_h);
    let tab_edge = match tab_look.edge() {
        tabs::TabEdge::Line => pal.line(),
        tabs::TabEdge::Rule => pal.rule(),
    };
    let turns = state.turns().max(1);
    let turn_label = format!("turn {turns}");
    let inner = rounded_box(buf, tbox, tab_edge, pal.ink(), &[], &[(&turn_label, pal.dim())]);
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
    let (total, view, off) = draw_transcript(buf, body_area, state, pal);
    scrollbar(
        buf,
        tbox.right() - 1,
        inner.y,
        inner.height,
        ScrollMetrics { total, view, off },
        pal,
    );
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
    if dock_h > 0 {
        draw_queue_dock(
            buf,
            Rect::new(mid_x + 2, dock_y, mid_w.saturating_sub(4), dock_h),
            state,
            pal,
        );
    }
    prompt::draw(buf, mid_x, prompt_bottom, mid_w, state, pal, false);
    draw_bar(buf, area, state, pal);
}

/// Draws the session under a dialog, where nothing of it can be clicked.
pub(crate) fn draw_behind(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_session(buf, area, state, pal);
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

fn draw_inspector(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let mut y = area.y;
    let end = area.bottom();
    let (word, hue, active) = match state.member_state {
        MemberState::Idle => ("ready", Hue::Line, false),
        MemberState::Thinking => ("thinking", Hue::Vio, true),
        MemberState::Tool => ("working", Hue::Ok, true),
        MemberState::NeedsYou => ("needs you", Hue::Acc, true),
    };
    let edge = if active { pal.hue_color(hue) } else { pal.rule };
    let word_style = if active {
        pal.fg(pal.hue_color(hue)).add_modifier(Modifier::BOLD)
    } else {
        pal.dim()
    };
    let rows = now_rows(state, pal, active, word);
    let height = (rows.len() as u16 + 2).min(end.saturating_sub(y));
    if height >= 3 {
        let inner = rounded_box(
            buf,
            Rect::new(area.x, y, area.width, height),
            pal.fg(edge),
            pal.ink(),
            &[("now", pal.dim()), (" · ", pal.line()), (word, word_style)],
            &[("×", pal.dim())],
        );
        state.add_hit(Rect::new(area.right().saturating_sub(4), y, 2, 1), "side:toggle");
        for (idx, row) in rows.iter().enumerate() {
            put_segs(buf, inner.x, inner.y + idx as u16, inner.width, row);
        }
        y += height;
    }
    if y + 4 > end {
        return;
    }
    let inner = rounded_box(
        buf,
        Rect::new(area.x, y, area.width, 4),
        pal.line(),
        pal.ink(),
        &[("context", pal.ink_bold())],
        &[("compact", pal.dim().add_modifier(Modifier::UNDERLINED))],
    );
    state.add_hit(Rect::new(area.right().saturating_sub(10), y, 8, 1), "ctx:compact");
    let bar_w = usize::from(inner.width.saturating_sub(12)).min(12);
    let mut cx = put_str(buf, inner.x, inner.y, 1, "▕", pal.line());
    cx = put_meter(
        buf,
        cx,
        inner.y,
        f64::from(state.context_percent.min(100)) / 100.0,
        bar_w,
        pal,
    );
    let pct = format!(" {}%", state.context_percent);
    cx = put_str(buf, cx, inner.y, inner.right().saturating_sub(cx), &pct, pal.ink_bold());
    let total = state.usage.input_tokens + state.usage.output_tokens + state.usage.cache_read_tokens;
    if total > 0 {
        put_str(
            buf,
            cx + 1,
            inner.y,
            inner.right().saturating_sub(cx + 1),
            &format!(" {}", fmt_short(total)),
            pal.dim(),
        );
    }
    let denom = state.usage.input_tokens + state.usage.cache_read_tokens;
    if inner.height > 1 {
        let detail = if denom > 0 {
            let pct = (state.usage.cache_read_tokens as f64 / denom as f64 * 100.0).round() as u64;
            format!("{pct}% cache")
        } else {
            format!("{}/{}", state.model.provider, state.model.id)
        };
        put_str(buf, inner.x, inner.y + 1, inner.width, &detail, pal.dim());
    }
}

fn now_rows(state: &AppState, pal: Palette, active: bool, _word: &str) -> Vec<Vec<(String, ratatui::style::Style)>> {
    let total = state.usage.input_tokens + state.usage.output_tokens + state.usage.cache_read_tokens;
    let turns = state.turns();
    let mut rows = Vec::new();
    if active {
        let mut left = Vec::new();
        if total > 0 {
            left.push((format!("{} tok", fmt_short(total)), pal.ink_bold()));
        } else {
            left.push((format!("{}% context", state.context_percent), pal.ink_bold()));
        }
        let mut right = Vec::new();
        if turns > 0 {
            right.push((format!("turn {turns}"), pal.dim()));
        }
        rows.push(crate::kit::lr(left, right, 27, pal));
        let mut left2 = Vec::new();
        if total > 0 {
            left2.push((format!("{}% context", state.context_percent), pal.text()));
        }
        let mut right2 = Vec::new();
        if state.cost_usd > 0.0 {
            right2.push((format!("${:.2}", state.cost_usd), pal.ok()));
        }
        rows.push(crate::kit::lr(left2, right2, 27, pal));
    } else {
        let has_error = matches!(state.transcript.last(), Some(TranscriptItem::Error { .. }));
        let label = if has_error { "provider error" } else { "your turn" };
        let style = if has_error { pal.err() } else { pal.dim() };
        let left = vec![("· ".to_owned(), pal.line()), (label.to_owned(), style)];
        let mut right = Vec::new();
        if state.cost_usd > 0.0 {
            right.push((format!("${:.2}", state.cost_usd), pal.ok()));
        }
        if turns > 0 {
            right.push((format!(" turn {turns}"), pal.dim()));
        }
        rows.push(crate::kit::lr(left, right, 27, pal));
        if total > 0 {
            rows.push(vec![(
                format!("{} tok · {}% context", fmt_short(total), state.context_percent),
                pal.dim(),
            )]);
        }
    }
    rows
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
