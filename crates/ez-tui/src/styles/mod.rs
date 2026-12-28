//! Element styles: how each part of a session is drawn, and how people pick one.
//!
//! An element owns a folder here. Its `mod.rs` turns app state into one plain view, names the trait a style
//! implements, and keeps `STYLES`, the table of its styles. Everything else asks the element for its current look
//! and calls it, so no code outside an element's folder knows which styles exist.

pub mod bar;
pub mod tabs;
pub mod thinking;
pub mod tokens;
pub mod tools;

use ez_protocol::StyleChoices;
use ratatui::buffer::Buffer;

use crate::theme::Palette;

/// What every style sees: the palette, the width and the animation clock.
pub struct DrawCtx<'a> {
    /// Target buffer.
    pub buf: &'a mut Buffer,
    /// Active palette.
    pub pal: Palette,
    /// Available width in cells.
    pub width: u16,
    /// Elapsed animation clock in milliseconds.
    pub tick_ms: u64,
    /// Motion intensity preference.
    pub motion: ez_protocol::Motion,
}

/// One way to draw an element: its config value, how Settings names it, and what draws it.
pub struct StyleEntry<C: 'static, L: ?Sized + 'static> {
    /// Value stored in the config.
    pub choice: C,
    /// Name shown in Settings.
    pub name: &'static str,
    /// One line describing the style.
    pub note: &'static str,
    /// The drawing code.
    pub look: &'static L,
}

/// Every style of one element, and where its choice is kept.
pub struct Styles<C: 'static, L: ?Sized + 'static> {
    /// Element name shown in Settings.
    pub name: &'static str,
    /// The element's styles, in Settings order.
    pub all: &'static [StyleEntry<C, L>],
    /// Reads the element's choice.
    pub get: fn(&StyleChoices) -> C,
    /// Stores the element's choice.
    pub set: fn(&mut StyleChoices, C),
}

impl<C: Copy + PartialEq, L: ?Sized> Styles<C, L> {
    fn index(&self, choices: &StyleChoices) -> usize {
        let choice = (self.get)(choices);
        self.all.iter().position(|style| style.choice == choice).unwrap_or(0)
    }

    /// The drawing code of the chosen style.
    pub fn look(&self, choices: &StyleChoices) -> &'static L {
        self.all[self.index(choices)].look
    }
}

/// An element as Settings sees it, whatever its styles draw.
pub trait Element: Sync {
    /// Name of the element.
    fn name(&self) -> &'static str;
    /// Name and note of each style.
    fn options(&self) -> Vec<(&'static str, &'static str)>;
    /// Position of the chosen style.
    fn chosen(&self, choices: &StyleChoices) -> usize;
    /// Chooses the style at a position; false when there is none.
    fn choose(&self, choices: &mut StyleChoices, index: usize) -> bool;

    /// Moves to the next style, starting over after the last.
    fn cycle(&self, choices: &mut StyleChoices) {
        let next = (self.chosen(choices) + 1) % self.options().len();
        self.choose(choices, next);
    }
}

impl<C: Copy + PartialEq + Sync, L: ?Sized + Sync> Element for Styles<C, L> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn options(&self) -> Vec<(&'static str, &'static str)> {
        self.all.iter().map(|style| (style.name, style.note)).collect()
    }

    fn chosen(&self, choices: &StyleChoices) -> usize {
        self.index(choices)
    }

    fn choose(&self, choices: &mut StyleChoices, index: usize) -> bool {
        self.all
            .get(index)
            .map(|style| (self.set)(choices, style.choice))
            .is_some()
    }
}

/// Every element people can restyle, in Settings order.
pub static ELEMENTS: [&dyn Element; 5] = [
    &tabs::STYLES,
    &bar::STYLES,
    &tokens::STYLES,
    &tools::STYLES,
    &thinking::STYLES,
];
