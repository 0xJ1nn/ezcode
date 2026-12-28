//! What moves in the text of the window: a shine over a word, and the bars of the highest effort.

use rune::{Color, El, Gradient, TextStyle, text};

use crate::look::{Look, blend};

/// A light that passes over a word from left to right, again and again.
#[derive(Debug, Clone, Copy)]
pub struct Shine {
    /// The word's colour.
    pub ink: Color,
    /// The colour of the light.
    pub light: Color,
    /// Half the light's width, as a part of the band it lies in.
    pub half: f32,
    /// How long one pass takes, in seconds.
    pub every: f64,
}

/// The light lies in a band this many times as wide as the word.
const BAND: f32 = 2.5;
/// Where the band is at the start and at the end of a pass, as CSS counts it.
const FROM: f32 = 1.15;
const TO: f32 = -0.35;

impl Shine {
    /// The light over the name of the highest effort.
    #[must_use]
    pub fn top(look: &Look) -> Self {
        Self {
            ink: look.ink,
            light: look.acc,
            half: 0.16,
            every: 3.0,
        }
    }

    /// The word with the light where it is at `now`.
    #[must_use]
    pub fn over(self, words: &str, style: TextStyle, now: f64) -> El {
        let word = text(words.to_owned()).font(style).color(self.ink);
        word.text_gradient(Gradient::linear_deg(100.0, self.stops(now)))
    }

    /// The colours along the word. The light may be beside it or half on it, so both ends take the colour they have.
    fn stops(self, now: f64) -> Vec<(f32, Color)> {
        let passed = (now / self.every).fract() as f32;
        let at = FROM + (TO - FROM) * passed;
        let start = at * (1.0 - BAND);
        let middle = start + BAND / 2.0;
        let half = self.half * BAND;
        let ink = |place: f32| blend(self.ink, self.light, (1.0 - (place - middle).abs() / half).max(0.0));
        let inside = [middle - half, middle, middle + half]
            .into_iter()
            .filter(|place| (0.0..1.0).contains(place));
        std::iter::once(0.0)
            .chain(inside)
            .chain([1.0])
            .map(|place| (place, ink(place)))
            .collect()
    }
}

/// How high the bar at place `at` stands at `now`, as a part of its full height.
#[must_use]
pub fn hop(at: usize, now: f64) -> f32 {
    let passed = ((now + at as f64 * 0.27) / 1.2).fract() as f32;
    let (half, way) = if passed < 0.5 {
        (passed * 2.0, (1.0, 0.42))
    } else {
        (passed * 2.0 - 1.0, (0.42, 1.0))
    };
    way.0 + (way.1 - way.0) * rune::Easing::EASE_IN_OUT.eval(half)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHINE: Shine = Shine {
        ink: Color::BLACK,
        light: Color::WHITE,
        half: 0.12,
        every: 2.6,
    };

    #[test]
    fn the_light_passes_from_one_side_to_the_other() {
        let brightest = |now: f64| {
            let stops = SHINE.stops(now);
            stops
                .into_iter()
                .max_by(|one, other| one.1.r.total_cmp(&other.1.r))
                .map(|(place, _)| place)
        };
        assert_eq!(
            SHINE.stops(0.0),
            [(0.0, Color::BLACK), (1.0, Color::BLACK)],
            "it starts beside the word"
        );
        let (early, late) = (brightest(1.1), brightest(1.5));
        assert!(early < late, "{early:?} then {late:?}");
    }

    #[test]
    fn a_bar_goes_down_and_comes_back() {
        assert!((hop(0, 0.0) - 1.0).abs() < 1e-4);
        assert!((hop(0, 0.6) - 0.42).abs() < 1e-4);
        assert!((hop(0, 1.2) - 1.0).abs() < 1e-4);
    }
}
