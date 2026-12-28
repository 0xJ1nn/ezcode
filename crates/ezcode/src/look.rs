//! The colours and the type of the design. Everything drawn uses these steps and nothing between them.

use rune::{Color, Family, Shadow, TextStyle};

/// The themes of the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    /// Dark, on black.
    Black,
    /// Dark, on grey.
    Graphite,
    /// Light, on white.
    White,
    /// Light, on silver.
    Silver,
}

/// One theme's colours: three surfaces, two inks, one hairline and one accent.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// The conversation and every card.
    pub bg: Color,
    /// The desk the sheets lie on.
    pub side: Color,
    /// What floats: menus and the prompt box.
    pub up: Color,
    /// A control at rest.
    pub fill: Color,
    /// A control under the pointer.
    pub fill2: Color,
    /// The line around a sheet.
    pub hair: Color,
    /// Text.
    pub ink: Color,
    /// Text that matters less.
    pub mut_: Color,
    /// A dot that is off.
    pub off: Color,
    /// The accent.
    pub acc: Color,
    /// Text on the accent.
    pub on_acc: Color,
    /// Added lines.
    pub add: Color,
    /// Removed lines, and what failed.
    pub del: Color,
    /// Whether the surfaces are dark.
    pub dark: bool,
    /// The part of a slider that slides.
    pub thumb: Color,
    /// The sheet and the theme's two soft colours, as the background draws them.
    pub light: [u32; 3],
    /// What floats and the theme's three colours, as the picture of the effort is drawn.
    pub glow: [u32; 4],
    shade: [Color; 2],
}

impl Theme {
    /// Its colours.
    #[must_use]
    pub fn look(self) -> Look {
        match self {
            Self::Black => Look::of(
                [
                    0x0a0a0b, 0x101012, 0x19191c, 0x1d1d20, 0x28282c, 0x232327, 0xededef, 0x98989f, 0x2e2e33,
                ],
                [0x5b8cff, 0x050505, 0x4cc38a, 0xff7a7a],
                [0x1f4fe6, 0x5b8cff, 0xe8f0ff],
                [0x0000_0066, 0x0000_0080],
            ),
            Self::Graphite => Look::of(
                [
                    0x18191b, 0x1e1f22, 0x27282c, 0x2a2b2f, 0x36373c, 0x303136, 0xf0f0f2, 0xa6a7ae, 0x3e3f45,
                ],
                [0x6e9aff, 0x050505, 0x5bcb96, 0xff8f8f],
                [0x4a5570, 0xc4d8ff, 0xffffff],
                [0x0000_0059, 0x0000_006b],
            ),
            Self::White => Look::of(
                [
                    0xffffff, 0xf7f7f8, 0xffffff, 0xefeff1, 0xe4e4e7, 0xe6e6e9, 0x111113, 0x62626a, 0xd9d9de,
                ],
                [0x1f4fe6, 0xffffff, 0x08713f, 0xbe2b2b],
                [0xc4d8ff, 0x5b8cff, 0x1f4fe6],
                [0x0000_000f, 0x0000_001f],
            ),
            Self::Silver => Look::of(
                [
                    0xfafafb, 0xe9eaed, 0xffffff, 0xecedf0, 0xdee0e4, 0xdddfe3, 0x0f1013, 0x585a63, 0xd0d2d8,
                ],
                [0x1f4fe6, 0xffffff, 0x076b3b, 0xb52828],
                [0xafc6f7, 0x3f70f2, 0x0b2a94],
                [0x0c0e_1412, 0x0c0e_1424],
            ),
        }
    }

    /// Whether the window's own parts, such as its menus, are dark.
    #[must_use]
    pub fn is_dark(self) -> bool {
        match self {
            Self::Black | Self::Graphite => true,
            Self::White | Self::Silver => false,
        }
    }
}

impl Look {
    fn of(surfaces: [u32; 9], marks: [u32; 4], light: [u32; 3], shade: [u32; 2]) -> Self {
        let [bg, side, up, fill, fill2, hair, ink, mut_, off] = surfaces.map(Color::srgb);
        let [acc, on_acc, add, del] = marks.map(Color::srgb);
        let dark = surfaces[0] < 0x80_0000;
        Self {
            bg,
            side,
            up,
            fill,
            fill2,
            hair,
            ink,
            mut_,
            off,
            acc,
            on_acc,
            add,
            del,
            // A slider lies on a filled track. Where the surfaces are dark, only the lightest grey stands out on it.
            thumb: if dark { off } else { up },
            dark,
            light: [surfaces[0], light[0], light[1]],
            glow: [surfaces[2], light[0], light[1], light[2]],
            shade: shade.map(Color::srgba),
        }
    }

    /// The hairline around a sheet, drawn outside it.
    #[must_use]
    pub fn ring(&self) -> Shadow {
        ring(self.hair)
    }

    /// The two shadows of something that floats.
    #[must_use]
    pub fn floats(&self) -> [Shadow; 2] {
        [below(1.0, 2.0, self.shade[0]), below(12.0, 32.0, self.shade[1])]
    }
}

/// A line one point wide around an element.
#[must_use]
pub fn ring(color: Color) -> Shadow {
    Shadow {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread: 1.0,
        color,
        inset: false,
    }
}

/// A soft shadow under an element.
#[must_use]
pub fn below(y: f32, blur: f32, color: Color) -> Shadow {
    Shadow {
        x: 0.0,
        y,
        blur,
        spread: 0.0,
        color,
        inset: false,
    }
}

/// `amount` of `to` in `from`, mixed as the design mixes: channel by channel, in the values a screen takes.
#[must_use]
pub fn blend(from: Color, to: Color, amount: f32) -> Color {
    let part = |from: f32, to: f32| {
        let from = rune::color::extended_srgb_encode(from);
        rune::color::extended_srgb_decode(from + (rune::color::extended_srgb_encode(to) - from) * amount)
    };
    Color {
        r: part(from.r, to.r),
        g: part(from.g, to.g),
        b: part(from.b, to.b),
        a: 1.0,
    }
}

/// The shadow a sheet lies on.
#[must_use]
pub fn lies() -> Shadow {
    below(1.0, 2.0, Color::BLACK.alpha(0.05))
}

const fn sans(size: f32, weight: f32, line_height: f32) -> TextStyle {
    TextStyle {
        line_height,
        ..TextStyle::new(size, weight)
    }
}

/// Small text.
pub const SMALL: TextStyle = sans(12.0, 400.0, 16.0);
/// Small text in the middle weight.
pub const SMALL_MEDIUM: TextStyle = sans(12.0, 500.0, 16.0);
/// Numbers that line up, small.
pub const SMALL_NUMBER: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..SMALL
};
/// The text of the window.
pub const BODY: TextStyle = sans(14.0, 400.0, 20.0);
/// The same in the middle weight.
pub const MEDIUM: TextStyle = sans(14.0, 500.0, 20.0);
/// Numbers that line up.
pub const NUMBER: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..BODY
};
/// What ez writes.
pub const ANSWER: TextStyle = sans(14.0, 400.0, 22.0);
/// What you type.
pub const TYPED: TextStyle = sans(16.0, 400.0, 24.0);
/// A question, and the heading of an answer.
pub const TITLE: TextStyle = sans(16.0, 500.0, 24.0);
/// Code.
pub const CODE: Family = Family::Mono;

/// A style in the font of the logo.
#[must_use]
pub const fn head(size: f32, weight: f32, line_height: f32, tracking: f32) -> TextStyle {
    TextStyle {
        family: Family::Named("Funnel Display Light"),
        tracking,
        ..sans(size, weight, line_height)
    }
}

/// The fonts of the design, as the website serves them.
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../../../site/assets/fonts/funnel-sans.woff2"),
    include_bytes!("../../../site/assets/fonts/funnel-display.woff2"),
    include_bytes!("../../../site/assets/fonts/geist-mono.woff2"),
];
/// The names of the text font and the code font, as the files call themselves: the one for text starts at its
/// lightest weight and holds every other.
pub const FAMILIES: (&str, &str) = ("Funnel Sans Light", "Geist Mono");

impl Look {
    /// The dots of this theme.
    #[must_use]
    pub fn dots(&self) -> crate::dots::Inks {
        crate::dots::Inks {
            off: self.off,
            half: blend(self.off, self.ink, 0.48),
            on: self.ink,
            top: self.acc,
        }
    }
}
