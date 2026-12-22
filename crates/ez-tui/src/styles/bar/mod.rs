//! Bottom bar under the prompt: dials for what the app really has, plus context, cost and help.

pub mod chips;
pub mod labels;
pub mod mode;
mod mode_menu;
pub mod prompt;
pub mod words;

use ez_core::BarStyle;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{fill, meter_segs, put_segs, put_str, seg_len};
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

/// Dials the app really has: permission mode and model.
pub fn dials(state: &AppState) -> Vec<Dial> {
    let mode = modes::spec(state.view.mode);
    vec![
        Dial {
            id: "mode",
            label: mode.name.to_owned(),
            hue: Some(mode.hue),
        },
        Dial {
            id: "model",
            label: state.view.model.id.clone(),
            hue: None,
        },
    ]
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

/// Draws the bottom bar across the bottom rows of the area and registers its click targets.
pub fn draw(ctx: &mut DrawCtx, state: &mut AppState, area: Rect) {
    let style = STYLES.look(&state.styles);
    let height = style.rows(area.width);
    let y = area.bottom().saturating_sub(1);
    fill(
        ctx.buf,
        Rect::new(area.x, y + 1 - height, area.width, height),
        ctx.pal.ink(),
    );
    let dials = dials(state);
    let x = area.x + 1;
    let _ = style.draw(ctx, x, y, &dials);
    let rects = style.dial_rects(x, y, &dials, area.width);
    let right_hits = draw_right(ctx, state, y);
    let control_x = rects.iter().find(|(_, id)| *id == "mode").map_or(x, |(rect, _)| rect.x);
    for (rect, target) in rects {
        state.add_hit(rect, format!("bar:{target}"));
    }
    for (rect, target) in right_hits {
        state.add_hit(rect, target);
    }
    mode_menu::draw(ctx, state, area, control_x, height);
}

fn draw_right(ctx: &mut DrawCtx, state: &AppState, y: u16) -> Vec<(Rect, &'static str)> {
    let pal = ctx.pal;
    let width = ctx.width;
    let wide = width >= 100;
    let mut segs: Vec<(String, Style, Option<&'static str>)> = Vec::new();
    if wide {
        let ratio = f64::from(state.view.context_percent.min(100)) / 100.0;
        for (text, style) in meter_segs(ratio, 8, pal) {
            segs.push((text, style, Some("header:ctx")));
        }
        segs.push((
            format!(" {}%   ", state.view.context_percent),
            pal.text(),
            Some("header:ctx"),
        ));
    }
    segs.push((format!("${:.2}", state.view.cost_usd), pal.ok(), Some("stage:cost")));
    segs.push(("    ".to_owned(), pal.text(), None));
    segs.push(("/".to_owned(), pal.ink_bold(), Some("key:palette")));
    segs.push((
        if wide { " commands   " } else { "  " }.to_owned(),
        pal.dim(),
        Some("key:palette"),
    ));
    segs.push(("?".to_owned(), pal.ink_bold(), Some("key:keys")));
    segs.push((if wide { " help" } else { "" }.to_owned(), pal.dim(), Some("key:keys")));
    let total = segs.iter().map(|(text, _, _)| text.chars().count()).sum::<usize>() as u16;
    let mut cx = (ctx.buf.area.right().saturating_sub(1))
        .saturating_sub(total)
        .max(ctx.buf.area.left());
    let mut hits = Vec::new();
    for (text, style, target) in segs {
        let len = text.chars().count() as u16;
        if len == 0 {
            continue;
        }
        put_str(ctx.buf, cx, y, len, &text, style);
        if let Some(target) = target {
            hits.push((Rect::new(cx, y, len, 1), target));
        }
        cx = cx.saturating_add(len);
    }
    hits
}

/// Draws dial words at a position and returns the next cell.
pub fn draw_words_at(ctx: &mut DrawCtx, x: u16, y: u16, dials: &[Dial], sep: &str) -> u16 {
    let segs = dial_words(dials, sep, ctx.pal);
    let len = seg_len(&segs) as u16;
    put_segs(ctx.buf, x, y, ctx.width, &segs);
    x.saturating_add(len)
}
