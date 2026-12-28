//! Terminal capability detection (truecolor, 256-colour, 16-colour, and default look).

use ez_protocol::Look;

/// Detected terminal display and input capabilities shown during setup and `ez doctor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// True when `COLORTERM` reports `truecolor` or `24bit`.
    pub truecolor: bool,
    /// True when `TERM` supports 256 or more colours.
    pub color_256: bool,
    /// True when running interactively on a terminal likely supporting SGR mouse.
    pub mouse: bool,
    /// True when UTF-8 locale is active for braille and box-drawing glyphs.
    pub braille: bool,
    /// True when kitty keyboard protocol is likely available (`TERM` / `TERM_PROGRAM`).
    pub kitty_keys: bool,
    /// True when OSC 52 clipboard is usually supported.
    pub osc52: bool,
}

impl Capabilities {
    /// Inspects environment variables without emitting terminal escape probes.
    pub fn detect() -> Self {
        let colorterm = std::env::var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let term = std::env::var("TERM").unwrap_or_default().to_ascii_lowercase();
        let term_prog = std::env::var("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
        let lang = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default()
            .to_ascii_uppercase();
        let truecolor = colorterm.contains("truecolor") || colorterm.contains("24bit");
        let color_256 = truecolor || term.contains("256color") || term.contains("kitty");
        let braille = lang.is_empty() || lang.contains("UTF-8") || lang.contains("UTF8");
        let kitty_keys = term.contains("kitty")
            || term_prog.contains("ghostty")
            || term_prog.contains("wezterm")
            || term_prog.contains("kitty");
        let mouse = term != "dumb" && !term.is_empty();
        let osc52 = mouse && term != "linux";
        Self {
            truecolor,
            color_256,
            mouse,
            braille,
            kitty_keys,
            osc52,
        }
    }

    /// Selects the default look matching detected colour capabilities.
    pub fn default_look(self) -> Look {
        if self.truecolor || self.color_256 {
            Look::Void
        } else {
            Look::Term16
        }
    }
}
