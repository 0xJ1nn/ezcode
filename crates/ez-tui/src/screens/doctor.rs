//! Doctor: what works on this computer and what needs a hand, by group.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, Segs, button, pad, put_center, put_segs, put_str, wrap_text};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// A check: its group, its name, how it went and what was found.
type Check = (String, String, &'static str, String);

const RERUN: &str = "key:rerun";

/// Renders the Doctor diagnostics screen.
pub fn draw_doctor(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [("r", "run again", RERUN), ("esc", "back", "key:back")];
    draw_keys(buf, area, &keys, state, pal);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    let title = [("doctor", pal.ink_bold())];
    if state.doctor_rows.is_empty() {
        let inner = Pane::new(Hue::Ok, &title).draw(buf, page, pal);
        let y = inner.y + inner.height / 2;
        put_center(buf, inner.x, inner.width, y, &[("No checks run yet.", pal.ink())]);
        return;
    }
    let checks = state.doctor_rows.clone();
    let inner = Pane::new(Hue::Ok, &title).draw(buf, Rect { height: 5, ..page }, pal);
    draw_summary(buf, inner, &checks, pal);
    let (label, y) = ("run again", inner.y + 1);
    let width = label.len() as u16 + 6;
    if inner.width > 74 {
        let x = inner.right() - width - 1;
        let end = button(buf, x, y, "r", label, false, pal);
        state.add_hit(Rect::new(x, y, end - x, 1), RERUN);
    }
    let rest = Rect::new(page.x, page.y + 5, page.width, page.height - 5);
    draw_groups(buf, rest, &checks, pal);
}

fn draw_summary(buf: &mut Buffer, inner: Rect, checks: &[Check], pal: Palette) {
    let count = |status: &str| checks.iter().filter(|check| check.2 == status).count();
    let (fine, better) = (count("pass"), count("warn"));
    let broken = checks.len() - fine - better;
    let mut words: Segs = checks
        .iter()
        .map(|check| ("■".to_owned(), pal.fg(pal.hue_color(sign(check.2).1))))
        .collect();
    words.push((format!("   {fine} fine"), pal.ok()));
    if better > 0 {
        words.push((format!("   {better} could be better"), pal.warn()));
    }
    if broken > 0 {
        words.push((format!("   {broken} to fix"), pal.err()));
    }
    put_segs(buf, inner.x + 1, inner.y + 1, inner.width.saturating_sub(2), &words);
}

fn sign(status: &str) -> (&'static str, Hue) {
    match status {
        "pass" => ("✓", Hue::Ok),
        "warn" => ("!", Hue::Warn),
        _ => ("✗", Hue::Err),
    }
}

/// The groups in columns, each under the shorter one so far. A group with a problem takes its colour.
fn draw_groups(buf: &mut Buffer, area: Rect, checks: &[Check], pal: Palette) {
    const CALM: [Hue; 4] = [Hue::Cyan, Hue::Vio, Hue::Acc, Hue::Rose];
    let mut groups: Vec<(&str, Vec<&Check>)> = Vec::new();
    for check in checks {
        match groups.iter_mut().find(|(name, _)| *name == check.0) {
            Some((_, list)) => list.push(check),
            None => groups.push((&check.0, vec![check])),
        }
    }
    let count = if area.width < 100 { 1 } else { 2 };
    let width = area.width / count;
    let mut tops = vec![area.y; usize::from(count)];
    // Rows get air between them where every group still fits that way.
    let tall: usize = groups.iter().map(|(_, list)| list.len() * 2 + 3).sum();
    let airy = tall <= usize::from(area.height) * usize::from(count) * 3 / 4;
    for ((name, list), calm) in groups.iter().zip(CALM.iter().cycle()) {
        let Some((column, top)) = tops.iter().copied().enumerate().min_by_key(|(_, top)| *top) else {
            return;
        };
        let x = area.x + column as u16 * width;
        let width = if column as u16 == count - 1 {
            area.right() - x
        } else {
            width
        };
        let gap = u16::from(airy);
        let told: Vec<Vec<String>> = list
            .iter()
            .map(|check| found(check, width.saturating_sub(26)))
            .collect();
        let rows: u16 = told.iter().map(|lines| lines.len() as u16 + gap).sum();
        let wanted = rows + 2 + gap;
        let height = wanted.min(area.bottom().saturating_sub(top));
        if height < 3 {
            return;
        }
        let worst = list.iter().map(|check| sign(check.2).1).find(|hue| *hue == Hue::Err);
        let title = [(*name, pal.ink_bold())];
        let pane = Pane::new(worst.unwrap_or(*calm), &title);
        let inner = pane.draw(buf, Rect::new(x, top, width, height), pal);
        let mut y = inner.y + gap;
        for (check, lines) in list.iter().zip(&told) {
            let room = inner.bottom().saturating_sub(y).min(lines.len() as u16);
            draw_check(
                buf,
                Rect::new(inner.x + 1, y, inner.width.saturating_sub(2), room),
                check,
                lines,
                pal,
            );
            y += lines.len() as u16 + gap;
        }
        tops[column] = top + height;
    }
    draw_about(buf, area, width, &tops, pal);
}

/// What a check found, in lines that fit. Only a problem takes more than one, because it says what to do.
fn found(check: &Check, room: u16) -> Vec<String> {
    if check.2 == "pass" {
        return vec![check.3.clone()];
    }
    wrap_text(&check.3, usize::from(room.max(10)))
}

fn draw_check(buf: &mut Buffer, area: Rect, check: &Check, lines: &[String], pal: Palette) {
    let (mark, hue) = sign(check.2);
    let fine = hue == Hue::Ok;
    let detail = if fine { pal.dim() } else { pal.fg(pal.hue_color(hue)) };
    for ((index, line), y) in lines.iter().enumerate().zip(area.y..area.bottom()) {
        if index == 0 {
            let name = [
                (format!("{mark} "), pal.fg(pal.hue_color(hue))),
                (pad(&check.1, 20), if fine { pal.text() } else { pal.ink_bold() }),
            ];
            put_segs(buf, area.x, y, area.width, &name);
        }
        put_str(buf, area.x + 22, y, area.width.saturating_sub(22), line, detail);
    }
}

/// Says what was looked at, in the room under the shortest column.
fn draw_about(buf: &mut Buffer, area: Rect, width: u16, tops: &[u16], pal: Palette) {
    let Some((column, top)) = tops.iter().copied().enumerate().min_by_key(|(_, top)| *top) else {
        return;
    };
    let x = area.x + column as u16 * width;
    let width = if column + 1 == tops.len() {
        area.right() - x
    } else {
        width
    };
    if area.bottom().saturating_sub(top) < 6 {
        return;
    }
    let text = "Your terminal, the config file, the keychain, git, and whether each provider has a key. \
                Nothing leaves this computer.";
    let room = width.saturating_sub(4);
    let lines = wrap_text(text, usize::from(room));
    let height = (lines.len() as u16 + 4).min(area.bottom() - top);
    let title = [("what this looks at", pal.ink_bold())];
    let inner = Pane::new(Hue::Acc, &title).draw(buf, Rect::new(x, top, width, height), pal);
    for (line, y) in lines.iter().zip(inner.y + 1..inner.bottom()) {
        put_str(buf, inner.x + 1, y, room, line, pal.dim());
    }
}
