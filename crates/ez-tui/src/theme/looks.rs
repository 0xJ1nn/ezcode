//! Exact Void, Paper, and 16-colour terminal palettes from the screen designs.

use ez_core::Look;
use ez_motion::Tone;
use ratatui::style::{Color, Modifier, Style};

/// Semantic palette matching `--t-*` variables in the screen design board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Background surface.
    pub bg: Color,
    /// Primary foreground ink.
    pub ink: Color,
    /// Secondary muted text.
    pub dim: Color,
    /// Borders, dividers, and empty track cells.
    pub line: Color,
    /// Primary brand accent (neon blue on Void/Paper).
    pub acc: Color,
    /// Success status (`done`, `+` diffs).
    pub ok: Color,
    /// Warning status.
    pub warn: Color,
    /// Error status (`-` diffs, failures).
    pub err: Color,
    /// Crew hue: planner violet.
    pub vio: Color,
    /// Crew hue: docs rose.
    pub rose: Color,
    /// Crew hue: scout cyan.
    pub cyan: Color,
}

impl Palette {
    /// Returns the exact palette for `look`.
    pub const fn for_look(look: Look) -> Self {
        match look {
            Look::Void => Self {
                bg: Color::Rgb(0x05, 0x05, 0x05),
                ink: Color::Rgb(0xf4, 0xf4, 0xf4),
                dim: Color::Rgb(0x8e, 0x8e, 0x95),
                line: Color::Rgb(0x5e, 0x5e, 0x64),
                acc: Color::Rgb(0x5b, 0x8c, 0xff),
                ok: Color::Rgb(0x3d, 0xdc, 0x97),
                warn: Color::Rgb(0xff, 0xb5, 0x47),
                err: Color::Rgb(0xff, 0x6b, 0x6b),
                vio: Color::Rgb(0xa9, 0x8b, 0xff),
                rose: Color::Rgb(0xff, 0x8f, 0xc7),
                cyan: Color::Rgb(0x4f, 0xd8, 0xff),
            },
            Look::Paper => Self {
                bg: Color::Rgb(0xff, 0xff, 0xff),
                ink: Color::Rgb(0x0a, 0x0a, 0x0a),
                dim: Color::Rgb(0x5e, 0x5e, 0x64),
                line: Color::Rgb(0x8e, 0x8e, 0x95),
                acc: Color::Rgb(0x1f, 0x4f, 0xe6),
                ok: Color::Rgb(0x0e, 0x9f, 0x62),
                warn: Color::Rgb(0xb7, 0x6e, 0x00),
                err: Color::Rgb(0xd6, 0x3b, 0x3b),
                vio: Color::Rgb(0x6b, 0x4f, 0xe0),
                rose: Color::Rgb(0xc9, 0x3f, 0x86),
                cyan: Color::Rgb(0x0a, 0x8d, 0xb3),
            },
            Look::Term16 => Self {
                bg: Color::Black,
                ink: Color::Gray,
                dim: Color::DarkGray,
                line: Color::DarkGray,
                acc: Color::Blue,
                ok: Color::Green,
                warn: Color::Yellow,
                err: Color::Red,
                vio: Color::Magenta,
                rose: Color::LightMagenta,
                cyan: Color::Cyan,
            },
        }
    }

    /// Style for primary text.
    pub const fn ink(self) -> Style {
        Style::new().fg(self.ink).bg(self.bg)
    }

    /// Style for bold primary text.
    pub const fn ink_bold(self) -> Style {
        Style::new().fg(self.ink).bg(self.bg).add_modifier(Modifier::BOLD)
    }

    /// Style for muted text.
    pub const fn dim(self) -> Style {
        Style::new().fg(self.dim).bg(self.bg)
    }

    /// Style for borders and inactive rules.
    pub const fn line(self) -> Style {
        Style::new().fg(self.line).bg(self.bg)
    }

    /// Style for active accent highlights.
    pub const fn acc(self) -> Style {
        Style::new().fg(self.acc).bg(self.bg)
    }

    /// Style for bold accent highlights.
    pub const fn acc_bold(self) -> Style {
        Style::new().fg(self.acc).bg(self.bg).add_modifier(Modifier::BOLD)
    }

    /// Reversed accent style for focused primary buttons.
    pub const fn acc_rev(self) -> Style {
        Style::new().fg(self.bg).bg(self.acc)
    }

    /// Reversed ink style for active segmented choices and jump buttons.
    pub const fn ink_rev(self) -> Style {
        Style::new().fg(self.bg).bg(self.ink)
    }

    /// Style for success markers and diff additions.
    pub const fn ok(self) -> Style {
        Style::new().fg(self.ok).bg(self.bg)
    }

    /// Style for warnings.
    pub const fn warn(self) -> Style {
        Style::new().fg(self.warn).bg(self.bg)
    }

    /// Style for errors and diff deletions.
    pub const fn err(self) -> Style {
        Style::new().fg(self.err).bg(self.bg)
    }

    /// Maps an `ez-motion` frame tone to the active look's style.
    pub const fn for_tone(self, tone: Tone) -> Style {
        match tone {
            Tone::Ink => self.ink(),
            Tone::Dim => self.dim(),
            Tone::Accent => self.acc(),
        }
    }
}
