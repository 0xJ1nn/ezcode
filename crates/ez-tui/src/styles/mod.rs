//! Element styles: one trait and one registry match per terminal element.

pub mod tabs;

use ez_core::{StyleChoices, TabsStyle};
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
    pub motion: ez_core::Motion,
}

/// One style as Settings lists it.
pub struct StyleInfo {
    /// Value written to the config.
    pub id: &'static str,
    /// Name shown in Settings.
    pub name: &'static str,
    /// One line describing the style.
    pub note: &'static str,
    /// Whether this entry is the chosen style.
    pub is: fn(&StyleChoices) -> bool,
    /// Selects this style in the config choices.
    pub set: fn(&mut StyleChoices),
}

/// Registry lookup for the tabs element.
pub fn tabs_style(choice: TabsStyle) -> &'static dyn tabs::TabStyle {
    match choice {
        TabsStyle::Folder => &tabs::folder::Folder,
        TabsStyle::Blocks => &tabs::blocks::Blocks,
        TabsStyle::Underline => &tabs::underline::Underline,
        TabsStyle::Numbers => &tabs::numbers::Numbers,
        TabsStyle::Boxes => &tabs::boxes::Boxes,
    }
}

/// Style entries for session tabs, in Settings order.
pub const TABS_STYLES: &[StyleInfo] = &[
    StyleInfo {
        id: "folder",
        name: "Folder",
        note: "The open tab joins its pane",
        is: |s| s.tabs == TabsStyle::Folder,
        set: |s| s.tabs = TabsStyle::Folder,
    },
    StyleInfo {
        id: "blocks",
        name: "Blocks",
        note: "The open tab is lit, the rest are quiet",
        is: |s| s.tabs == TabsStyle::Blocks,
        set: |s| s.tabs = TabsStyle::Blocks,
    },
    StyleInfo {
        id: "underline",
        name: "Underline",
        note: "Lightest. A line under the open one",
        is: |s| s.tabs == TabsStyle::Underline,
        set: |s| s.tabs = TabsStyle::Underline,
    },
    StyleInfo {
        id: "numbers",
        name: "Numbers",
        note: "Numbered, like tmux",
        is: |s| s.tabs == TabsStyle::Numbers,
        set: |s| s.tabs = TabsStyle::Numbers,
    },
    StyleInfo {
        id: "boxes",
        name: "Boxes",
        note: "Most visible, two rows taller",
        is: |s| s.tabs == TabsStyle::Boxes,
        set: |s| s.tabs = TabsStyle::Boxes,
    },
];
