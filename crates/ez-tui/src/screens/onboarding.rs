//! Setup: every choice of the first start on one page, with the object beside it where there is room.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{clip, put_segs, put_str, select_row};
use crate::modes;
use crate::prompt::wrap::cells;
use crate::screens::header::{draw_ground, draw_keys};
use crate::screens::object::draw_object;
use crate::store::setup::LOOKS;
use crate::store::{AppState, SetupRow};
use crate::theme::{Palette, look_label};

/// The least width with room for the object beside the choices.
const WIDE: u16 = 100;
/// The least height with room for the object above them.
const TALL: u16 = 38;
/// The rows the choices take with free rows between them.
const AIRY: u16 = 19;

/// Draws the page.
pub fn draw_onboarding(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_ground(buf, area, pal);
    let brand = [("›", pal.acc_bold()), ("ez", pal.ink_bold()), (" setup", pal.dim())];
    put_segs(buf, area.x + 1, area.y, 12, &brand);
    let keys = [
        ("↑↓", "move", ""),
        ("←→", "change", "key:turn"),
        ("⏎", "next", "key:next"),
    ];
    draw_keys(buf, area, &keys, state, pal);
    let (x, top, width) = draw_scene(buf, area, state, pal);
    let bottom = area.bottom() - 1;
    let gap = u16::from(bottom.saturating_sub(top) >= AIRY);
    let view_h = bottom.saturating_sub(top);
    let scroll = setup_scroll(state.setup_row, gap, view_h);
    let mut page = Page {
        x,
        y: i32::from(top) - i32::from(scroll),
        top,
        width,
        bottom,
        gap,
    };
    if let Some(row) = page.next() {
        put_str(buf, row.x, row.y, row.width, "Welcome to ez", pal.ink_bold());
    }
    if let Some(row) = page.next() {
        let about = clip("All of it can change later in Settings.", usize::from(row.width));
        put_str(buf, row.x, row.y, row.width, &about, pal.dim());
    }
    page.y += i32::from(gap);
    let looks: Vec<(&str, bool)> = LOOKS
        .iter()
        .map(|look| (look_label(*look), *look == state.look))
        .collect();
    page.choices(buf, (SetupRow::Look, "look"), &looks, "", state, pal);
    draw_model(buf, &mut page, state, pal);
    let modes = state.setup_modes();
    let names: Vec<(&str, bool)> = modes
        .iter()
        .map(|mode| (mode.name, mode.mode == state.default_mode))
        .collect();
    let note = modes::spec(state.default_mode).note;
    page.choices(
        buf,
        (SetupRow::Permissions, "what it may do without asking"),
        &names,
        note,
        state,
        pal,
    );
    let picked = state.setup_row == SetupRow::Start;
    if let Some(row) = page.next() {
        if picked {
            select_row(buf, row.x - 2, row.y, row.width + 2, pal);
        }
        let style = if picked {
            pal.acc_rev().add_modifier(Modifier::BOLD)
        } else {
            pal.ink_rev()
        };
        let end = put_str(buf, row.x, row.y, row.width, " Start ", style);
        state.add_hit(Rect::new(row.x, row.y, end - row.x, 1), "setup:start");
    }
}

/// Vertical scroll offset keeping the selected setup row inside `view_h`.
fn setup_scroll(row: SetupRow, gap: u16, view_h: u16) -> u16 {
    let g = gap;
    let look_top = 2 + g;
    let model_top = look_top + 2 + g;
    let perm_top = model_top + 3 + g;
    let start_top = perm_top + 3 + g;
    let (sel_top, sel_end) = match row {
        SetupRow::Look => (0, look_top + 2),
        SetupRow::Model => (model_top, model_top + 3),
        SetupRow::Permissions => (perm_top, perm_top + 3),
        SetupRow::Start => (start_top, start_top + 1),
    };
    if sel_end <= view_h {
        0
    } else {
        sel_end.saturating_sub(view_h).min(sel_top)
    }
}

/// Where on the page the next line goes.
struct Page {
    x: u16,
    y: i32,
    top: u16,
    width: u16,
    bottom: u16,
    gap: u16,
}

impl Page {
    fn next(&mut self) -> Option<Rect> {
        let y = self.y;
        self.y += 1;
        if y < i32::from(self.top) || y >= i32::from(self.bottom) {
            return None;
        }
        Some(Rect::new(self.x, y as u16, self.width, 1))
    }

    /// The name of a question, and the row of its answers under it.
    fn question(&mut self, buf: &mut Buffer, name: &str, is_here: bool, pal: Palette) -> Option<Rect> {
        let title = self.next();
        let row = self.next();
        if let Some(title) = title {
            put_str(
                buf,
                title.x,
                title.y,
                title.width,
                name,
                if is_here { pal.vio() } else { pal.dim() },
            );
        }
        if is_here && let Some(row) = row {
            select_row(buf, row.x - 2, row.y, row.width + 2, pal);
        }
        row
    }

    /// A question whose answers stand beside each other.
    fn choices(
        &mut self,
        buf: &mut Buffer,
        (question, name): (SetupRow, &str),
        answers: &[(&str, bool)],
        note: &str,
        state: &mut AppState,
        pal: Palette,
    ) {
        if let Some(row) = self.question(buf, name, state.setup_row == question, pal) {
            let mut x = row.x;
            for (index, (answer, is_taken)) in answers.iter().enumerate() {
                let style = if *is_taken {
                    pal.acc_rev().add_modifier(Modifier::BOLD)
                } else {
                    pal.text()
                };
                let width = cells(answer) as u16 + 2;
                let end = put_str(
                    buf,
                    x,
                    row.y,
                    row.right().saturating_sub(x),
                    &format!(" {answer} "),
                    style,
                );
                let hit = if question == SetupRow::Look { "look" } else { "mode" };
                state.add_hit(Rect::new(x, row.y, end - x, 1), format!("setup:{hit}:{index}"));
                x += width + 1;
            }
        }
        if !note.is_empty()
            && let Some(row) = self.next()
        {
            let shown = clip(note, usize::from(row.width.saturating_sub(1)));
            put_str(buf, row.x + 1, row.y, row.width.saturating_sub(1), &shown, pal.dim());
        }
        self.y += i32::from(self.gap);
    }
}

/// The model in use, or how to get one.
fn draw_model(buf: &mut Buffer, page: &mut Page, state: &mut AppState, pal: Palette) {
    let row = page.question(buf, "model", state.setup_row == SetupRow::Model, pal);
    let connected = state.connected();
    let model = &state.view.model;
    let has_model = !model.id.is_empty();
    let words = if has_model {
        let is_there = connected.contains(&model.provider);
        let mark = if is_there {
            ("✓ ", pal.ok())
        } else {
            ("○ ", pal.line())
        };
        let provider = state.provider_title(&model.provider);
        let provider = if is_there {
            provider
        } else {
            format!("{provider} needs a key")
        };
        vec![
            (mark.0.to_owned(), mark.1),
            (state.model_name().to_owned(), pal.ink()),
            (format!("  {provider}"), pal.dim()),
        ]
    } else {
        vec![
            ("○ ".to_owned(), pal.line()),
            ("pick one, or add a key".to_owned(), pal.ink()),
        ]
    };
    let found: Vec<String> = connected.iter().map(|name| state.provider_title(name)).collect();
    let note = match found.len() {
        0 => "ez found no key on this computer yet".to_owned(),
        1..=3 => format!("ready on this computer: {}", found.join(", ")),
        many => format!(
            "ready on this computer: {} and {} more",
            found[..2].join(", "),
            many - 2
        ),
    };
    if let Some(row) = row {
        put_segs(buf, row.x + 1, row.y, row.width.saturating_sub(1), &words);
        state.add_hit(row, "setup:model");
    }
    if let Some(row) = page.next() {
        let shown = clip(&note, usize::from(row.width.saturating_sub(1)));
        put_str(buf, row.x + 1, row.y, row.width.saturating_sub(1), &shown, pal.dim());
    }
    page.y += i32::from(page.gap);
}

/// Draws the object where there is room for it, and returns where the choices go: its corner and width.
fn draw_scene(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) -> (u16, u16, u16) {
    let (width, height) = (area.width, area.height);
    if width >= WIDE {
        let column = (width * 27 / 50).min(66);
        let beside = Rect::new(
            area.x + column + 8,
            area.y + 2,
            width - column - 11,
            height.saturating_sub(4),
        );
        draw_object(buf, beside, state, pal);
        return (
            area.x + 5,
            area.y + (height.saturating_sub(24) / 2).max(3).min(height / 4),
            column,
        );
    }
    let (x, column) = (area.x + 3, width.saturating_sub(6));
    if height < TALL {
        return (x, area.y + 2, column);
    }
    let rows = (height - 24).min(14);
    draw_object(buf, Rect::new(area.x, area.y + 2, width, rows), state, pal);
    (x, area.y + 3 + rows, column)
}
