//! Exact brand palettes and tint arithmetic matching `brand/tui/src/head.html`.

use ez_motion::Tone;
use ez_protocol::Look;
use ratatui::style::{Color, Modifier, Style};

/// Semantic hue used for marks, frames, badges and tints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    /// Primary brand accent.
    Acc,
    /// Success and added lines.
    Ok,
    /// Warnings and numbers.
    Warn,
    /// Errors and removed lines.
    Err,
    /// Planner and thinking violet.
    Vio,
    /// Docs and MCP rose.
    Rose,
    /// Reading and searching cyan.
    Cyan,
    /// Diff additions.
    Add,
    /// Diff deletions.
    Del,
    /// Hairlines and neutral rules.
    Line,
}

/// Semantic palette matching `--t-*` variables in the screen design board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Active look this palette belongs to.
    pub look: Look,
    /// Background surface.
    pub bg: Color,
    /// Body text.
    pub text: Color,
    /// Bright primary foreground ink.
    pub ink: Color,
    /// Secondary muted text.
    pub dim: Color,
    /// Soft secondary text.
    pub soft: Color,
    /// Labels, hairlines and muted markers.
    pub line: Color,
    /// Keycap text.
    pub key: Color,
    /// Neutral rule and empty meter track.
    pub rule: Color,
    /// Card step one.
    pub s1: Color,
    /// Card step two.
    pub s2: Color,
    /// Card step three.
    pub s3: Color,
    /// Added lines and diff additions.
    pub add: Color,
    /// Deleted lines and diff deletions.
    pub del: Color,
    /// Primary brand accent (neon blue on ez dark/light).
    pub acc: Color,
    /// Success status.
    pub ok: Color,
    /// Warning status.
    pub warn: Color,
    /// Error status.
    pub err: Color,
    /// Crew hue: planner violet.
    pub vio: Color,
    /// Crew hue: docs rose.
    pub rose: Color,
    /// Crew hue: scout cyan.
    pub cyan: Color,
    /// Tint strength as a percentage of the hue mixed into `bg`.
    pub mix: u8,
}

impl Palette {
    /// Returns the exact palette for `look`.
    pub const fn for_look(look: Look) -> Self {
        match look {
            Look::Void => Self {
                look,
                bg: Color::Rgb(0x05, 0x05, 0x05),
                text: Color::Rgb(0xe6, 0xe6, 0xe8),
                ink: Color::Rgb(0xff, 0xff, 0xff),
                dim: Color::Rgb(0x8e, 0x8e, 0x95),
                soft: Color::Rgb(0x9a, 0x9a, 0x9a),
                line: Color::Rgb(0x5e, 0x5e, 0x64),
                key: Color::Rgb(0xbd, 0xbd, 0xc2),
                rule: Color::Rgb(0x3a, 0x3a, 0x3f),
                s1: Color::Rgb(0x0e, 0x0e, 0x0f),
                s2: Color::Rgb(0x18, 0x18, 0x1a),
                s3: Color::Rgb(0x23, 0x23, 0x26),
                add: Color::Rgb(0x3d, 0xdc, 0x97),
                del: Color::Rgb(0xff, 0x6b, 0x6b),
                acc: Color::Rgb(0x5b, 0x8c, 0xff),
                ok: Color::Rgb(0x3d, 0xdc, 0x97),
                warn: Color::Rgb(0xff, 0xb5, 0x47),
                err: Color::Rgb(0xff, 0x6b, 0x6b),
                vio: Color::Rgb(0xa9, 0x8b, 0xff),
                rose: Color::Rgb(0xff, 0x8f, 0xc7),
                cyan: Color::Rgb(0x4f, 0xd8, 0xff),
                mix: 13,
            },
            Look::Paper => Self {
                look,
                bg: Color::Rgb(0xff, 0xff, 0xff),
                text: Color::Rgb(0x23, 0x23, 0x26),
                ink: Color::Rgb(0x0a, 0x0a, 0x0a),
                dim: Color::Rgb(0x5e, 0x5e, 0x64),
                soft: Color::Rgb(0x5e, 0x5e, 0x64),
                line: Color::Rgb(0x8e, 0x8e, 0x95),
                key: Color::Rgb(0x3a, 0x3a, 0x3f),
                rule: Color::Rgb(0xbd, 0xbd, 0xc2),
                s1: Color::Rgb(0xf4, 0xf4, 0xf4),
                s2: Color::Rgb(0xe6, 0xe6, 0xe8),
                s3: Color::Rgb(0xbd, 0xbd, 0xc2),
                add: Color::Rgb(0x0e, 0x9f, 0x62),
                del: Color::Rgb(0xd6, 0x3b, 0x3b),
                acc: Color::Rgb(0x1f, 0x4f, 0xe6),
                ok: Color::Rgb(0x0e, 0x9f, 0x62),
                warn: Color::Rgb(0xb7, 0x6e, 0x00),
                err: Color::Rgb(0xd6, 0x3b, 0x3b),
                vio: Color::Rgb(0x6b, 0x4f, 0xe0),
                rose: Color::Rgb(0xc9, 0x3f, 0x86),
                cyan: Color::Rgb(0x0a, 0x8d, 0xb3),
                mix: 9,
            },
            Look::Mono => Self {
                look,
                bg: Color::Rgb(0x05, 0x05, 0x05),
                text: Color::Rgb(0xe6, 0xe6, 0xe8),
                ink: Color::Rgb(0xff, 0xff, 0xff),
                dim: Color::Rgb(0x8e, 0x8e, 0x95),
                soft: Color::Rgb(0x9a, 0x9a, 0x9a),
                line: Color::Rgb(0x5e, 0x5e, 0x64),
                key: Color::Rgb(0xbd, 0xbd, 0xc2),
                rule: Color::Rgb(0x3a, 0x3a, 0x3f),
                s1: Color::Rgb(0x0e, 0x0e, 0x0f),
                s2: Color::Rgb(0x18, 0x18, 0x1a),
                s3: Color::Rgb(0x23, 0x23, 0x26),
                add: Color::Rgb(0x3d, 0xdc, 0x97),
                del: Color::Rgb(0xff, 0x6b, 0x6b),
                acc: Color::Rgb(0x5b, 0x8c, 0xff),
                ok: Color::Rgb(0x3d, 0xdc, 0x97),
                warn: Color::Rgb(0xff, 0xb5, 0x47),
                err: Color::Rgb(0xff, 0x6b, 0x6b),
                vio: Color::Rgb(0xa9, 0x8b, 0xff),
                rose: Color::Rgb(0xff, 0x8f, 0xc7),
                cyan: Color::Rgb(0x4f, 0xd8, 0xff),
                mix: 0,
            },
            // 16 colours uses the terminal's own ANSI palette, mapped to the closest named
            // colour for each --t-* token: #000000 Black, #e5e5e5 Gray, #ffffff White,
            // #7f7f7f DarkGray, #00cd00 Green, #cd0000 Red, #5c5cff Blue, #cdcd00 Yellow,
            // #cd00cd Magenta, #ff00ff LightMagenta, #00cdcd Cyan.
            Look::Term16 => Self {
                look,
                bg: Color::Black,
                text: Color::Gray,
                ink: Color::White,
                dim: Color::DarkGray,
                soft: Color::DarkGray,
                line: Color::DarkGray,
                key: Color::Gray,
                rule: Color::DarkGray,
                s1: Color::Black,
                s2: Color::Black,
                s3: Color::Black,
                add: Color::Green,
                del: Color::Red,
                acc: Color::Blue,
                ok: Color::Green,
                warn: Color::Yellow,
                err: Color::Red,
                vio: Color::Magenta,
                rose: Color::LightMagenta,
                cyan: Color::Cyan,
                mix: 0,
            },
        }
    }

    /// Returns the full-strength colour for `hue`.
    pub const fn hue_color(self, hue: Hue) -> Color {
        match hue {
            Hue::Acc => self.acc,
            Hue::Ok => self.ok,
            Hue::Warn => self.warn,
            Hue::Err => self.err,
            Hue::Vio => self.vio,
            Hue::Rose => self.rose,
            Hue::Cyan => self.cyan,
            Hue::Add => self.add,
            Hue::Del => self.del,
            Hue::Line => self.line,
        }
    }

    /// Mixes `hue` into the background at the look's tint strength.
    pub fn tint(self, hue: Hue) -> Color {
        match self.look {
            Look::Mono => match hue {
                Hue::Add | Hue::Del => self.bg,
                _ => self.s1,
            },
            Look::Term16 => self.bg,
            Look::Void | Look::Paper => {
                let strength = match hue {
                    Hue::Add | Hue::Del => f64::from(self.mix) * 1.3,
                    _ => f64::from(self.mix),
                };
                mix_into(self.bg, self.hue_color(hue), strength)
            }
        }
    }

    /// Mixes `hue` into the background at half tint strength for framed interiors.
    pub fn faint(self, hue: Hue) -> Color {
        match self.look {
            Look::Mono | Look::Term16 => self.bg,
            Look::Void | Look::Paper => mix_into(self.bg, self.hue_color(hue), f64::from(self.mix) * 0.45),
        }
    }

    /// Mixes `hue` into the background at 55% for frame hairlines.
    pub fn edge(self, hue: Hue) -> Color {
        match self.look {
            Look::Term16 => self.hue_color(hue),
            Look::Void | Look::Paper | Look::Mono => mix_into(self.bg, self.hue_color(hue), 55.0),
        }
    }

    /// Style for text in `color`, on whatever surface is under it.
    pub const fn fg(self, color: Color) -> Style {
        Style::new().fg(color)
    }

    /// Style for body text.
    pub const fn text(self) -> Style {
        self.fg(self.text)
    }

    /// Style for bright primary text.
    pub const fn ink(self) -> Style {
        self.fg(self.ink)
    }

    /// Style for bold primary text.
    pub const fn ink_bold(self) -> Style {
        self.fg(self.ink).add_modifier(Modifier::BOLD)
    }

    /// Style for muted text.
    pub const fn dim(self) -> Style {
        self.fg(self.dim)
    }

    /// Style for soft text.
    pub const fn soft(self) -> Style {
        self.fg(self.soft)
    }

    /// Style for labels and hairlines.
    pub const fn line(self) -> Style {
        self.fg(self.line)
    }

    /// Style for keycap text.
    pub const fn key(self) -> Style {
        self.fg(self.key)
    }

    /// Style for neutral rules.
    pub const fn rule(self) -> Style {
        self.fg(self.rule)
    }

    /// Style for card step one.
    pub const fn s1(self) -> Style {
        self.fg(self.s1)
    }

    /// Style for card step two.
    pub const fn s2(self) -> Style {
        self.fg(self.s2)
    }

    /// Style for card step three.
    pub const fn s3(self) -> Style {
        self.fg(self.s3)
    }

    /// Style for diff additions.
    pub const fn add(self) -> Style {
        self.fg(self.add)
    }

    /// Style for diff deletions.
    pub const fn del(self) -> Style {
        self.fg(self.del)
    }

    /// Style for active accent highlights.
    pub const fn acc(self) -> Style {
        self.fg(self.acc)
    }

    /// Style for bold accent highlights.
    pub const fn acc_bold(self) -> Style {
        self.fg(self.acc).add_modifier(Modifier::BOLD)
    }

    /// Reversed accent style for focused primary buttons and chips.
    pub const fn acc_rev(self) -> Style {
        Style::new().fg(self.bg).bg(self.acc)
    }

    /// Reversed ink style for active segmented choices and jump buttons.
    pub const fn ink_rev(self) -> Style {
        Style::new().fg(self.bg).bg(self.ink)
    }

    /// Style for success markers.
    pub const fn ok(self) -> Style {
        self.fg(self.ok)
    }

    /// Style for warnings.
    pub const fn warn(self) -> Style {
        self.fg(self.warn)
    }

    /// Style for errors.
    pub const fn err(self) -> Style {
        self.fg(self.err)
    }

    /// Style for planner violet.
    pub const fn vio(self) -> Style {
        self.fg(self.vio)
    }

    /// Style for docs rose.
    pub const fn rose(self) -> Style {
        self.fg(self.rose)
    }

    /// Style for scout cyan.
    pub const fn cyan(self) -> Style {
        self.fg(self.cyan)
    }

    /// Maps an `ez-motion` frame tone to the active look's style.
    pub const fn for_tone(self, tone: Tone) -> Style {
        match tone {
            Tone::Ink => self.ink(),
            // Only 16 colours have a grey between ink and dim that is meant for pictures.
            Tone::Text if matches!(self.look, Look::Term16) => self.text(),
            Tone::Text => self.ink(),
            Tone::Dim => self.dim(),
            Tone::Accent => self.acc(),
        }
    }
}

/// On-screen label for `look`.
pub const fn look_label(look: Look) -> &'static str {
    match look {
        Look::Void => "ez dark",
        Look::Paper => "ez light",
        Look::Mono => "ez mono",
        Look::Term16 => "16 colours",
    }
}

fn mix_into(bg: Color, hue: Color, percent: f64) -> Color {
    let (Color::Rgb(br, bg_g, bb), Color::Rgb(hr, hg, hb)) = (bg, hue) else {
        return hue;
    };
    let mix = |back: u8, front: u8| -> u8 {
        ((f64::from(front) * percent + f64::from(back) * (100.0 - percent)) / 100.0).round() as u8
    };
    Color::Rgb(mix(br, hr), mix(bg_g, hg), mix(bb, hb))
}
