//! Sessions manager (`^s`): every saved session, and where the picked one stands.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::input::actions::found_sessions;
use crate::kit::{
    Pane, ScrollMetrics, Segs, button, columns, facts, field, put_center, put_gauge, put_right, put_segs, scrollbar,
    spread, squares, tilde, wash,
};
use crate::screens::diff::path_end;
use crate::screens::header::{draw_header, draw_keys};
use crate::screens::session_rows::{draw_row_pair, standing};
use crate::store::{AppState, SavedSession, SessionView, TranscriptItem};
use crate::theme::{Hue, Palette};

/// Renders the full Sessions manager and search screen (`^s`).
pub fn draw_sessions(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [("⏎", "resume", "key:resume"), ("esc", "back", "key:back")];
    draw_keys(buf, area, &keys, state, pal);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    let side = if page.width < 100 {
        0
    } else {
        (page.width * 38 / 100).max(42)
    };
    let left = Rect {
        width: page.width - side,
        ..page
    };
    let count = format!(" {}", state.sessions.len());
    let title = [("sessions", pal.ink_bold()), (count.as_str(), pal.dim())];
    let inner = Pane::new(Hue::Vio, &title).draw(buf, left, pal);
    let row = Rect::new(inner.x + 1, inner.y + 1, inner.width.saturating_sub(2), 1);
    field(buf, row, &state.query, "search titles, folders and models", pal);
    let found = found_sessions(state);
    let picked = state.selected.min(found.len().saturating_sub(1));
    state.selected = picked;
    let Some(saved) = found.get(picked).map(|index| state.sessions[*index].clone()) else {
        let words = if state.sessions.is_empty() {
            "No sessions yet."
        } else {
            "No matching sessions."
        };
        let y = inner.y + inner.height / 2;
        put_center(buf, inner.x, inner.width, y, &[(words, pal.ink())]);
        if side > 0 {
            let place = Rect::new(left.right(), page.y, side, page.height);
            let detail = Pane::new(Hue::Acc, &[]).draw(buf, place, pal);
            if state.sessions.is_empty() {
                put_center(
                    buf,
                    detail.x,
                    detail.width,
                    detail.y + detail.height / 2,
                    &[(words, pal.dim())],
                );
            } else {
                put_center(
                    buf,
                    detail.x,
                    detail.width,
                    detail.y + detail.height / 2,
                    &[(words, pal.dim())],
                );
                let hint = "Try a different search.";
                if detail.height > 3 {
                    put_center(
                        buf,
                        detail.x,
                        detail.width,
                        detail.y + detail.height / 2 + 1,
                        &[(hint, pal.line())],
                    );
                }
            }
        }
        return;
    };
    let list = Rect::new(inner.x, inner.y + 3, inner.width, inner.height.saturating_sub(5));
    draw_list(buf, list, &found, state, pal);
    draw_actions(buf, (inner.x + 1, inner.bottom() - 1), state, pal);
    if side > 0 {
        let place = Rect::new(left.right(), page.y, side, page.height);
        draw_picked(buf, place, &saved, state, pal);
    }
}

fn draw_list(buf: &mut Buffer, area: Rect, found: &[usize], state: &mut AppState, pal: Palette) {
    // Two lines for each, with a free one between them where there is room.
    let step = if area.height >= 24 { 3 } else { 2 };
    let view = usize::from((area.height + 1) / step).max(1);
    let first = (state.selected + 1).saturating_sub(view);
    for (row, at) in (0_u16..).zip(first..found.len().min(first + view)) {
        let saved = state.sessions[found[at]].clone();
        let place = Rect::new(area.x, area.y + row * step, area.width, 2);
        if at == state.selected {
            wash(buf, place, (Hue::Acc, 0.32), (Hue::Vio, 0.12), pal);
        }
        draw_row_pair(buf, place, state, &saved, at == state.selected, pal);
        state.add_hit(place, format!("home:session:{}", saved.id));
    }
    let metrics = ScrollMetrics {
        total: found.len(),
        view,
        off: first,
    };
    scrollbar(buf, area.right(), area.y, area.height, metrics, pal);
}

fn draw_actions(buf: &mut Buffer, at: (u16, u16), state: &mut AppState, pal: Palette) {
    let mut x = at.0;
    for (key, word, target) in [
        ("⏎", "resume", "key:resume"),
        ("alt+f", "fork", "key:fork"),
        ("alt+x", "delete", "key:delete"),
    ] {
        let end = button(buf, x, at.1, key, word, target == "key:resume", pal);
        state.add_hit(Rect::new(x, at.1, end - x, 1), target);
        x = end + 1;
    }
}

/// Where the picked session stands. One that is open tells more.
fn draw_picked(buf: &mut Buffer, area: Rect, saved: &SavedSession, state: &AppState, pal: Palette) {
    let open = state.sessions_open().find(|view| view.id == saved.id);
    let turns = match saved.turns {
        1 => "1 turn".to_owned(),
        turns => format!("{turns} turns"),
    };
    let one = |text: String, style| vec![(text, style)];
    let (now, now_style) = standing(state, saved, pal);
    let mut rows: Vec<(&str, Segs)> = vec![
        ("folder", one(tilde(&saved.folder), pal.ink())),
        ("model", one(saved.model.clone(), pal.cyan())),
        ("used", one(now, now_style)),
    ];
    if let Some(branch) = open.and_then(|view| view.branch.clone()) {
        rows.push(("branch", one(branch, pal.vio())));
    }
    if let Some(cost) = open.and_then(SessionView::cost) {
        rows.push(("spent", one(format!("${cost:.2}"), pal.ok())));
    }
    rows.push(("go on", one(format!("ez --resume {}", saved.id), pal.dim())));
    let share = open.and_then(|view| state.share_of(view));
    let extra = if share.is_some() { 2 } else { 0 };
    let height = (rows.len() as u16 + 4 + extra).min(area.height);
    let title = [(saved.title.as_str(), pal.ink_bold())];
    let right = [(turns.as_str(), pal.dim())];
    let inner = Pane::new(Hue::Acc, &title)
        .right(&right)
        .draw(buf, Rect { height, ..area }, pal);
    let place = Rect::new(
        inner.x + 1,
        inner.y + 1,
        inner.width.saturating_sub(2),
        inner.height - 1,
    );
    let y = facts(buf, place, &rows, Hue::Acc, pal) + 1;
    if let Some(share) = share
        && y < inner.bottom()
    {
        facts(
            buf,
            Rect { y, height: 1, ..place },
            &[("full ", Vec::new())],
            Hue::Acc,
            pal,
        );
        let hues = [Hue::Acc, Hue::Vio, Hue::Rose];
        put_gauge(buf, (place.x + 8, y), share, place.width.saturating_sub(8), &hues, pal);
    }
    let rest = Rect::new(area.x, area.y + height, area.width, area.height - height);
    match open {
        Some(view) if !view.transcript.is_empty() => draw_open(buf, rest, view, pal),
        _ if rest.height > 4 => {
            let inner = Pane::new(Hue::Vio, &[("closed", pal.ink_bold())]).draw(buf, rest, pal);
            let words = [("⏎ opens it in a tab, with its files and history.", pal.dim())];
            put_segs(buf, inner.x + 1, inner.y + 1, inner.width.saturating_sub(2), &words);
        }
        _ => {}
    }
}

fn draw_open(buf: &mut Buffer, area: Rect, view: &SessionView, pal: Palette) {
    let mut area = area;
    if !view.files.is_empty() && area.height > 8 {
        let shown = view
            .files
            .len()
            .min(usize::from(area.height / 2).saturating_sub(4))
            .max(1);
        let height = shown as u16 + 4;
        let count = format!(" {}", view.files.len());
        let title = [("files", pal.ink_bold()), (count.as_str(), pal.dim())];
        let inner = Pane::new(Hue::Warn, &title).draw(buf, Rect { height, ..area }, pal);
        for (file, y) in view.files.iter().take(shown).zip(inner.y + 1..) {
            let room = usize::from(inner.width).saturating_sub(20);
            let name = [(path_end(&file.path, room), pal.cyan())];
            put_segs(buf, inner.x + 1, y, inner.width, &name);
            let mut right = squares(file.added, file.removed, 5, pal);
            let count = |sign: &str, lines: u64| {
                if lines > 0 {
                    format!("{sign}{lines}")
                } else {
                    String::new()
                }
            };
            right.push((format!("{:>5}", count("+", file.added)), pal.ok()));
            right.push((format!("{:>5}", count("−", file.removed)), pal.err()));
            put_right(buf, inner.right() - 1, y, &right);
        }
        area = Rect::new(area.x, area.y + height, area.width, area.height - height);
    }
    if area.height < 5 {
        return;
    }
    let tokens = |item: &TranscriptItem| match item {
        TranscriptItem::TurnEnd { usage, .. } => {
            Some((usage.input_tokens + usage.output_tokens + usage.cache_read_tokens) as f32)
        }
        _ => None,
    };
    let turns: Vec<f32> = view.transcript.iter().filter_map(tokens).collect();
    let most = turns.iter().copied().fold(1.0, f32::max);
    let area = Rect {
        height: area.height.min(14),
        ..area
    };
    let inner = Pane::new(Hue::Ok, &[("tokens by turn", pal.ink_bold())]).draw(buf, area, pal);
    let parts: Vec<f32> = turns.iter().map(|tokens| tokens / most).collect();
    let height = inner.height.saturating_sub(2).min(10);
    let place = Rect::new(
        inner.x + 1,
        inner.bottom() - 1 - height,
        inner.width.saturating_sub(2),
        height,
    );
    columns(
        buf,
        place,
        &spread(&parts, place.width),
        &[Hue::Ok, Hue::Cyan, Hue::Acc],
        pal,
    );
}
