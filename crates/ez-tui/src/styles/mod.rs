//! Element styles: one trait and one registry match per terminal element.

pub mod bar;
pub mod tabs;
pub mod thinking;
pub mod tokens;
pub mod tools;

use ez_core::{BarStyle, StyleChoices, TabsStyle, ThinkingStyle, TokensStyle, ToolsStyle};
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

/// Elements Settings lists, in order.
pub const ELEMENTS: [&str; 5] = ["tabs", "bar", "tokens", "tools", "thinking"];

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

/// Registry lookup for the thinking element.
pub fn thinking_style(choice: ThinkingStyle) -> &'static dyn thinking::ThinkingStyle {
    match choice {
        ThinkingStyle::Full => &thinking::full::Full,
        ThinkingStyle::Ticker => &thinking::ticker::Ticker,
        ThinkingStyle::Framed => &thinking::framed::Framed,
        ThinkingStyle::Fading => &thinking::fading::Fading,
    }
}

/// Style entries for thinking, in Settings order.
pub const THINKING_STYLES: &[StyleInfo] = &[
    StyleInfo {
        id: "full",
        name: "Full text",
        note: "All of it, in grey italic",
        is: |s| s.thinking == ThinkingStyle::Full,
        set: |s| s.thinking = ThinkingStyle::Full,
    },
    StyleInfo {
        id: "ticker",
        name: "Ticker",
        note: "One line that keeps moving",
        is: |s| s.thinking == ThinkingStyle::Ticker,
        set: |s| s.thinking = ThinkingStyle::Ticker,
    },
    StyleInfo {
        id: "framed",
        name: "Framed",
        note: "In a frame of its own",
        is: |s| s.thinking == ThinkingStyle::Framed,
        set: |s| s.thinking = ThinkingStyle::Framed,
    },
    StyleInfo {
        id: "fading",
        name: "Fading lines",
        note: "Only the last three lines, older ones fade",
        is: |s| s.thinking == ThinkingStyle::Fading,
        set: |s| s.thinking = ThinkingStyle::Fading,
    },
];

/// Registry lookup for the tool call element.
pub fn tools_style(choice: ToolsStyle) -> &'static dyn tools::ToolStyle {
    match choice {
        ToolsStyle::Framed => &tools::framed::Framed,
        ToolsStyle::Tree => &tools::tree::Tree,
        ToolsStyle::Cards => &tools::cards::Cards,
        ToolsStyle::Columns => &tools::columns::Columns,
        ToolsStyle::Badges => &tools::badges::Badges,
    }
}

/// Style entries for tool calls, in Settings order.
pub const TOOLS_STYLES: &[StyleInfo] = &[
    StyleInfo {
        id: "framed",
        name: "Framed",
        note: "A frame per step, in its colour",
        is: |s| s.tools == ToolsStyle::Framed,
        set: |s| s.tools = ToolsStyle::Framed,
    },
    StyleInfo {
        id: "tree",
        name: "Tree",
        note: "Dot and branch. Least ink, easy to copy",
        is: |s| s.tools == ToolsStyle::Tree,
        set: |s| s.tools = ToolsStyle::Tree,
    },
    StyleInfo {
        id: "cards",
        name: "Cards",
        note: "Filled blocks without lines",
        is: |s| s.tools == ToolsStyle::Cards,
        set: |s| s.tools = ToolsStyle::Cards,
    },
    StyleInfo {
        id: "columns",
        name: "Columns",
        note: "Time, step and result in columns",
        is: |s| s.tools == ToolsStyle::Columns,
        set: |s| s.tools = ToolsStyle::Columns,
    },
    StyleInfo {
        id: "badges",
        name: "Badges",
        note: "The step is a coloured badge",
        is: |s| s.tools == ToolsStyle::Badges,
        set: |s| s.tools = ToolsStyle::Badges,
    },
];

/// Registry lookup for the token line element.
pub fn tokens_style(choice: TokensStyle) -> &'static dyn tokens::TokenStyle {
    match choice {
        TokensStyle::Line => &tokens::line::Line,
        TokensStyle::Chips => &tokens::chips::Chips,
        TokensStyle::Bar => &tokens::bar::TokenBar,
        TokensStyle::Trace => &tokens::trace::Trace,
        TokensStyle::Ledger => &tokens::ledger::Ledger,
    }
}

/// Style entries for token lines, in Settings order.
pub const TOKENS_STYLES: &[StyleInfo] = &[
    StyleInfo {
        id: "line",
        name: "One line",
        note: "Plain and small",
        is: |s| s.tokens == TokensStyle::Line,
        set: |s| s.tokens = TokensStyle::Line,
    },
    StyleInfo {
        id: "chips",
        name: "Chips",
        note: "Each number in its own colour",
        is: |s| s.tokens == TokensStyle::Chips,
        set: |s| s.tokens = TokensStyle::Chips,
    },
    StyleInfo {
        id: "bar",
        name: "Token bar",
        note: "See what was cached, new and written",
        is: |s| s.tokens == TokensStyle::Bar,
        set: |s| s.tokens = TokensStyle::Bar,
    },
    StyleInfo {
        id: "trace",
        name: "Speed trace",
        note: "The speed as a moving line",
        is: |s| s.tokens == TokensStyle::Trace,
        set: |s| s.tokens = TokensStyle::Trace,
    },
    StyleInfo {
        id: "ledger",
        name: "Ledger",
        note: "Numbers over labels, easy to scan",
        is: |s| s.tokens == TokensStyle::Ledger,
        set: |s| s.tokens = TokensStyle::Ledger,
    },
];

/// Registry lookup for the bottom bar element.
pub fn bar_style(choice: BarStyle) -> &'static dyn bar::BarLook {
    match choice {
        BarStyle::Chips => &bar::chips::Chips,
        BarStyle::Mode => &bar::mode::Mode,
        BarStyle::Words => &bar::words::Words,
        BarStyle::Labels => &bar::labels::Labels,
        BarStyle::Prompt => &bar::prompt::Prompt,
    }
}

/// Style entries for the bottom bar, in Settings order.
pub const BAR_STYLES: &[StyleInfo] = &[
    StyleInfo {
        id: "chips",
        name: "Chips",
        note: "Each control is a small button",
        is: |s| s.bar == BarStyle::Chips,
        set: |s| s.bar = BarStyle::Chips,
    },
    StyleInfo {
        id: "mode",
        name: "Mode first",
        note: "The mode comes first and in colour",
        is: |s| s.bar == BarStyle::Mode,
        set: |s| s.bar = BarStyle::Mode,
    },
    StyleInfo {
        id: "words",
        name: "Plain words",
        note: "Quietest. Words and dots",
        is: |s| s.bar == BarStyle::Words,
        set: |s| s.bar = BarStyle::Words,
    },
    StyleInfo {
        id: "labels",
        name: "Labels",
        note: "A small label over each value",
        is: |s| s.bar == BarStyle::Labels,
        set: |s| s.bar = BarStyle::Labels,
    },
    StyleInfo {
        id: "prompt",
        name: "In the prompt",
        note: "Set into the edge of the prompt",
        is: |s| s.bar == BarStyle::Prompt,
        set: |s| s.bar = BarStyle::Prompt,
    },
];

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

/// Style entries for one element index.
pub fn list(element: usize) -> &'static [StyleInfo] {
    match element {
        0 => TABS_STYLES,
        1 => BAR_STYLES,
        2 => TOKENS_STYLES,
        3 => TOOLS_STYLES,
        _ => THINKING_STYLES,
    }
}

/// The chosen entry for one element index.
pub fn current(styles: &StyleChoices, element: usize) -> &'static StyleInfo {
    let items = list(element);
    items.iter().find(|info| (info.is)(styles)).unwrap_or(&items[0])
}

/// Selects one style by id for an element index.
pub fn choose(styles: &mut StyleChoices, element: usize, id: &str) -> bool {
    if let Some(info) = list(element).iter().find(|info| info.id == id) {
        (info.set)(styles);
        true
    } else {
        false
    }
}

/// Moves one element to its next style.
pub fn cycle(styles: &mut StyleChoices, element: usize) {
    let items = list(element);
    let index = items.iter().position(|info| (info.is)(styles)).unwrap_or(0);
    (items[(index + 1) % items.len()].set)(styles);
}
