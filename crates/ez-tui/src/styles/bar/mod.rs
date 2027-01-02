//! Bottom bar under the prompt: dials for what the app really has, plus context, cost and help.

pub mod chips;
pub mod labels;
pub mod mode;
mod mode_menu;
mod numbers;
pub mod prompt;
pub mod status;
pub mod words;

use ez_protocol::BarStyle;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{fill, put_segs, seg_len, wash};
use crate::modes;
use crate::store::AppState;
use crate::styles::{DrawCtx, StyleEntry, Styles};
use crate::theme::{Hue, Palette};

/// One control shown in the bar.
#[derive(Debug, Clone)]
pub struct Dial {
    /// Control identifier used for click targets.
    pub id: &'static str,
    /// Visible value.
    pub label: String,
    /// Hue that says what the control is set to, when it has one.
    pub hue: Option<Hue>,
}

/// Drawing contract for one bar style.
pub trait BarLook: Sync {
    /// Rows the bar takes at this width.
    fn rows(&self, width: u16) -> u16;
    /// Whether the dials sit in the prompt's bottom edge instead.
    fn in_prompt(&self) -> bool {
        false
    }
    /// Draws the dials from (x, y) and returns the next free cell.
    fn draw(&self, ctx: &mut DrawCtx, x: u16, y: u16, dials: &[Dial]) -> u16;
    /// Click rectangles for each dial, in the same order as the dials slice.
    fn dial_rects(&self, x: u16, y: u16, dials: &[Dial], width: u16) -> Vec<(Rect, &'static str)>;
}

/// Every bottom bar style. A new one is a file in this folder and a row here.
pub static STYLES: Styles<BarStyle, dyn BarLook> = Styles {
    name: "bottom bar",
    all: &[
        StyleEntry {
            choice: BarStyle::Chips,
            name: "Chips",
            note: "Each control is a small button",
            look: &chips::Chips,
        },
        StyleEntry {
            choice: BarStyle::Mode,
            name: "Mode first",
            note: "The mode comes first and in colour",
            look: &mode::Mode,
        },
        StyleEntry {
            choice: BarStyle::Words,
            name: "Plain words",
            note: "Quietest. Words and dots",
            look: &words::Words,
        },
        StyleEntry {
            choice: BarStyle::Labels,
            name: "Labels",
            note: "A small label over each value",
            look: &labels::Labels,
        },
        StyleEntry {
            choice: BarStyle::Prompt,
            name: "In the prompt",
            note: "Set into the edge of the prompt",
            look: &prompt::Prompt,
        },
    ],
    get: |choices| choices.bar,
    set: |choices, choice| choices.bar = choice,
};

/// How many dials always show: the mode and the model.
const ALWAYS: usize = 2;

/// Dials the app really has, the ones that give way first at the end: permission mode, model, effort and provider.
pub fn dials(state: &mut AppState) -> Vec<Dial> {
    let mode = modes::spec(state.view.mode);
    let plain = |id, label| Dial { id, label, hue: None };
    let mut dials = vec![
        Dial {
            id: "mode",
            label: mode.name.to_owned(),
            hue: Some(mode.hue),
        },
        plain("model", state.model_name().to_owned()),
    ];
    if state.view.model.id.is_empty() {
        return dials;
    }
    dials.extend(state.effort_in_use().map(|effort| plain("effort", effort.to_owned())));
    let provider = &state.view.model.provider;
    if !provider.is_empty() {
        dials.push(plain("provider", state.provider_title(provider)));
    }
    dials
}

/// Leaves out the provider, then the effort, until the dials take no more than `room` cells.
pub fn fit(dials: &mut Vec<Dial>, room: usize, taken: impl Fn(&[Dial]) -> usize) {
    while dials.len() > ALWAYS && taken(dials) > room {
        dials.pop();
    }
}

/// Renders dial runs separated by a string.
pub fn dial_words(dials: &[Dial], sep: &str, pal: Palette) -> Vec<(String, Style)> {
    let mut out = Vec::new();
    for (index, dial) in dials.iter().enumerate() {
        if index > 0 {
            out.push((sep.to_owned(), pal.line()));
        }
        let style = match dial.hue {
            Some(hue) => pal.fg(pal.hue_color(hue)).add_modifier(Modifier::BOLD),
            None => pal.text(),
        };
        out.push((dial.label.clone(), style));
    }
    out
}

/// Draws the bottom bar across the bottom rows of the area and registers its click targets. Returns the part of its
/// last row that is still free.
pub fn draw(ctx: &mut DrawCtx, state: &mut AppState, area: Rect) -> Rect {
    let style = STYLES.look(&state.styles);
    let (col_x, col_w) = crate::screens::session::reading_column(area);
    let height = style.rows(col_w);
    let y = area.bottom().saturating_sub(1);
    let ground = Rect::new(area.x, y + 1 - height, area.width, height);
    fill(ctx.buf, ground, ctx.pal.canvas());
    wash(ctx.buf, ground, (Hue::Acc, 0.08), (Hue::Vio, 0.04), ctx.pal);
    let mut dials = dials(state);
    let x = col_x;
    let right_edge = col_x.saturating_add(col_w);
    let room = col_w.saturating_sub(numbers::least(ctx, state) + 3);
    fit(&mut dials, usize::from(room), |dials| {
        let rects = style.dial_rects(x, y, dials, col_w);
        rects.last().map_or(0, |(rect, _)| usize::from(rect.right() - x))
    });
    let prev_width = ctx.width;
    ctx.width = col_w;
    let end = style.draw(ctx, x, y, &dials);
    ctx.width = prev_width;
    let from = if style.in_prompt() { x } else { end };
    let rects = style.dial_rects(x, y, &dials, col_w);
    let right_hits = numbers::draw(ctx, state, y, from, right_edge);
    let free_from = if style.in_prompt() { x } else { end + 3 };
    let numbers = right_hits.iter().map(|(rect, _)| rect.x).min().unwrap_or(right_edge);
    for (rect, target) in rects {
        state.add_hit(rect, format!("bar:{target}"));
    }
    for (rect, target) in right_hits {
        state.add_hit(rect, target);
    }
    mode_menu::draw(ctx, state, area);
    Rect::new(free_from, y, numbers.saturating_sub(free_from + 2), 1)
}

/// Draws dial words at a position and returns the next cell.
pub fn draw_words_at(ctx: &mut DrawCtx, x: u16, y: u16, dials: &[Dial], sep: &str) -> u16 {
    let segs = dial_words(dials, sep, ctx.pal);
    let len = seg_len(&segs) as u16;
    put_segs(ctx.buf, x, y, ctx.width, &segs);
    x.saturating_add(len)
}
