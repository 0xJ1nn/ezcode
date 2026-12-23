//! Setup: a few questions, one per step. Every step has an answer picked, so Enter goes through.

use ez_core::{Look, Motion};
use ez_models::{Catalog, ModelSet};
use ez_motion::loaders::raised;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, button, clip, fill, put_right, put_segs, put_str, render_motion_frame, select_row, wrap_text};
use crate::modes::MODES;
use crate::screens::header::draw_keys;
use crate::screens::models::set_note;
use crate::store::AppState;
use crate::theme::{Hue, Palette, look_label};

/// The looks in the order they are offered.
pub const LOOKS: [Look; 4] = [Look::Void, Look::Paper, Look::Mono, Look::Term16];
/// The amounts of motion in the order they are offered.
pub const MOTIONS: [Motion; 3] = [Motion::Full, Motion::Calm, Motion::Off];

/// One question of setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The colours.
    Look,
    /// The first model set.
    Model,
    /// What ez may do without asking.
    Permissions,
    /// How much moves.
    Motion,
    /// Done.
    Ready,
}

impl Step {
    /// Every step in order.
    pub const ALL: [Self; 5] = [Self::Look, Self::Model, Self::Permissions, Self::Motion, Self::Ready];

    /// The step at a place; past the end it is the last one.
    pub fn at(index: usize) -> Self {
        Self::ALL[index.min(Self::ALL.len() - 1)]
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Look => "Look",
            Self::Model => "Model",
            Self::Permissions => "Permissions",
            Self::Motion => "Motion",
            Self::Ready => "Ready",
        }
    }

    const fn question(self) -> (&'static str, &'static str) {
        match self {
            Self::Look => ("How should ez look?", "Change it any time in Settings."),
            Self::Model => (
                "Which models?",
                "Take a set, or pick later: your first message then asks. You can switch at any time, also in the \
                 middle of a session.",
            ),
            Self::Permissions => (
                "What may ez do without asking?",
                "New sessions start this way. shift+tab changes it while you work.",
            ),
            Self::Motion => ("How much motion?", "Change it any time in Settings."),
            Self::Ready => ("Ready.", "Run ez in any folder to open it there."),
        }
    }

    /// What can be picked, and a word about each.
    fn options(self, catalog: &Catalog) -> Vec<(String, String)> {
        let pair = |name: &str, note: &str| (name.to_owned(), note.to_owned());
        match self {
            Self::Look => {
                let notes = [
                    "the default",
                    "the same on white",
                    "colour only on the marks",
                    "your terminal's own palette",
                ];
                LOOKS
                    .iter()
                    .zip(notes)
                    .map(|(look, note)| pair(look_label(*look), note))
                    .collect()
            }
            Self::Model => {
                let named = |set: ModelSet| (set.label.clone(), set_note(&set));
                let mut sets: Vec<_> = catalog.sets().into_iter().map(named).collect();
                sets.push(pair("Pick later", ""));
                sets
            }
            Self::Permissions => MODES.iter().map(|mode| pair(mode.name, mode.note)).collect(),
            Self::Motion => vec![
                pair("Full", "the object turns and lights move"),
                pair("Calm", "the object stands still"),
                pair("Off", "nothing moves"),
            ],
            Self::Ready => vec![pair("Open ez", "")],
        }
    }
}

/// Renders the step of setup that is open.
pub fn draw_onboarding(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    state.tab = state.tab.min(Step::ALL.len() - 1);
    let step = Step::at(state.tab);
    draw_steps(buf, area, state.tab, pal);
    let keys = [
        ("⏎", "next", "key:next"),
        ("esc", "back", "key:step:back"),
        ("↑↓", "choose", "key:choose"),
    ];
    draw_keys(buf, area, &keys, state, pal);
    let options = step.options(&state.catalog);
    state.selected %= options.len();
    let side = if area.width >= 110 { area.width * 2 / 5 } else { 0 };
    let left = area.x + 4;
    let width = area.width.saturating_sub(side + 8);
    let (title, about) = step.question();
    let mut y = area.y + if area.height >= 20 { 4 } else { 2 };
    put_str(buf, left, y, width, title, pal.ink_bold());
    y += 2;
    for line in wrap_text(about, usize::from(width)) {
        put_str(buf, left, y, width, &line, pal.dim());
        y += 1;
    }
    y += 1;
    let foot = area.bottom().saturating_sub(3);
    let gap = if y + options.len() as u16 * 2 < foot { 2 } else { 1 };
    for ((index, (name, note)), y) in options.iter().enumerate().zip((y..foot).step_by(gap)) {
        let picked = index == state.selected;
        let row = Rect::new(left - 2, y, width, 1);
        if picked {
            select_row(buf, row.x, y, row.width, pal);
        }
        let words = [
            (
                if picked { "● " } else { "○ " },
                if picked { pal.acc() } else { pal.line() },
            ),
            (name.as_str(), if picked { pal.ink_bold() } else { pal.text() }),
            ("  ", pal.text()),
            (note.as_str(), pal.dim()),
        ];
        put_segs(buf, left, y, width.saturating_sub(3), &words);
        state.add_hit(row, format!("setup:{index}"));
    }
    let word = if step == Step::Ready { "open ez ›" } else { "next ›" };
    let end = button(buf, left, foot, "⏎", word, true, pal);
    state.add_hit(Rect::new(left, foot, end - left, 1), "key:next");
    if state.tab > 0 {
        let from = end + 2;
        let end = button(buf, from, foot, "esc", "back", false, pal);
        state.add_hit(Rect::new(from, foot, end - from, 1), "key:step:back");
    }
    if side > 0 {
        let place = Rect::new(area.right() - side - 2, area.y + 2, side, area.height.saturating_sub(4));
        draw_preview(buf, place, step, state, pal);
    }
}

/// The name, and where in the steps this is.
fn draw_steps(buf: &mut Buffer, area: Rect, at: usize, pal: Palette) {
    let name = [("›", pal.acc_bold()), ("ez", pal.ink_bold()), (" setup", pal.dim())];
    put_segs(buf, area.x + 1, area.y, 12, &name);
    let mut steps = Vec::new();
    for (index, step) in Step::ALL.iter().enumerate() {
        let (dot, style) = match index {
            index if index == at => ("● ", pal.acc()),
            index if index < at => ("● ", pal.ink()),
            _ => ("○ ", pal.line()),
        };
        steps.push((dot.to_owned(), style));
        if area.width >= 80 {
            let style = if index == at { pal.ink_bold() } else { pal.dim() };
            steps.push((format!("{}  ", step.name()), style));
        }
    }
    steps.push((format!(" {} of {}", at + 1, Step::ALL.len()), pal.dim()));
    put_right(buf, area.right() - 1, area.y, &steps);
}

/// The object and a few lines in the look that is picked, before it is taken.
fn draw_preview(buf: &mut Buffer, area: Rect, step: Step, state: &AppState, pal: Palette) {
    let shown = if step == Step::Look {
        Palette::for_look(LOOKS[state.selected % LOOKS.len()])
    } else {
        pal
    };
    let title = [("preview", pal.dim())];
    let right = [(look_label(shown.look), pal.dim())];
    let inner = Pane::new(Hue::Vio, &title).right(&right).draw(buf, area, pal);
    fill(buf, inner, shown.canvas());
    let still = step == Step::Motion && state.selected > 0;
    let tick = if still || state.motion != Motion::Full {
        1_500
    } else {
        state.tick_ms
    };
    let frame = raised::frame(tick, inner.width.min(34), inner.height.saturating_sub(6).min(14));
    render_motion_frame(buf, inner.x + 1, inner.y + 1, &frame, shown);
    if inner.height < 14 {
        return;
    }
    let width = inner.width.saturating_sub(2);
    let y = inner.bottom() - 3;
    let you = [("› ", shown.acc_bold()), ("add billing webhooks", shown.ink())];
    put_segs(buf, inner.x + 1, y, width, &you);
    let path = clip("billing/webhooks.ts", usize::from(width.saturating_sub(18)));
    let edit = [
        ("● ", shown.acc()),
        ("edit ", shown.ink_bold()),
        (path.as_str(), shown.cyan()),
        ("  +18", shown.ok()),
        (" −4", shown.err()),
    ];
    put_segs(buf, inner.x + 1, y + 1, width, &edit);
}
