//! Dots, for the two small signs that something is alive: a working session, and the pulse in the island.

use rune::{Color, El, Shape, canvas};

/// How many points apart the dots are.
const STEP: f32 = 4.0;
/// A dot's width.
const DOT: f32 = STEP * 0.76;
/// The places around the middle dot, in the order the light goes.
const AROUND: [(usize, usize); 8] = [(0, 0), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1)];

/// What each level of a dot is drawn in.
#[derive(Debug, Clone, Copy)]
pub struct Inks {
    /// Off.
    pub off: Color,
    /// Fading.
    pub half: Color,
    /// On.
    pub on: Color,
    /// On, and the highest.
    pub top: Color,
}

fn display(across: usize, down: usize, ink: impl Fn(usize, usize) -> Color) -> El {
    let mut shape = Shape::with_capacity(across * down);
    for y in 0..down {
        for x in 0..across {
            let at = |n: usize| (n as f32 + 0.5) * STEP - DOT / 2.0;
            shape = shape.rounded_rect([at(x), at(y), DOT, DOT], DOT / 2.0, ink(x, y));
        }
    }
    canvas(shape).size(across as f32 * STEP, down as f32 * STEP)
}

/// A light that goes round while a session works.
#[must_use]
pub fn working(tick: usize, inks: Inks) -> El {
    display(3, 3, |x, y| match AROUND.iter().position(|place| *place == (x, y)) {
        Some(place) => match (tick + 800 - place) % 8 {
            0 => inks.on,
            1 | 2 => inks.half,
            _ => inks.off,
        },
        None => inks.off,
    })
}

/// The pulse of the session that is shown.
#[must_use]
pub fn pulse(tick: usize, inks: Inks) -> El {
    let n = tick as f32;
    display(7, 5, |x, y| {
        let (x, up) = (x as f32, 5.0 - y as f32);
        let high = 1.0 + 1.6 * (1.0 + (x * 0.9 + n * 0.55).sin() * (x * 0.37 - n * 0.31).sin());
        if up > high {
            inks.off
        } else if up > high - 1.0 && high > 3.0 {
            inks.top
        } else {
            inks.on
        }
    })
}
