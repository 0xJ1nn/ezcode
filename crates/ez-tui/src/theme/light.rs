//! Light: brand hues mixed into the canvas, so a look still repaints all of it.
//!
//! ez dark and ez light are lit. ez mono and 16 colours keep plain surfaces, and every drawing helper falls back to
//! what those looks showed before.

use ez_protocol::Look;
use ratatui::style::{Color, Modifier, Style};

use crate::theme::{Hue, Palette};

impl Palette {
    /// Whether this look has light.
    pub const fn is_lit(self) -> bool {
        matches!(self.look, Look::Void | Look::Paper)
    }

    /// A hue at strength `k`, 0 to 1, on the canvas. Light on white needs less.
    pub fn glow(self, hue: Hue, k: f32) -> Color {
        let k = if matches!(self.look, Look::Paper) { k * 0.75 } else { k };
        mix(self.bg, self.hue_color(hue), k)
    }

    /// The hue as a small label: its own light under its own bright letters. Plain looks keep `plain`.
    pub fn badge(self, hue: Hue, k: f32, plain: Style) -> Style {
        if self.is_lit() {
            let fg = self.fg(self.hue_color(hue));
            fg.bg(self.glow(hue, k)).add_modifier(Modifier::BOLD)
        } else {
            plain
        }
    }

    /// The name of a pane, set into its edge: brighter than its hue, on the hue's light.
    pub fn name_tab(self, hue: Hue) -> Style {
        let fg = mix(self.hue_color(hue), self.ink, 0.35);
        Style::new()
            .fg(fg)
            .bg(self.glow(hue, 0.34))
            .add_modifier(Modifier::BOLD)
    }

    /// The surface of a keycap.
    pub fn cap(self) -> Color {
        if self.is_lit() {
            self.glow(Hue::Acc, 0.3)
        } else {
            self.s3
        }
    }

    /// The canvas, for clearing cells before drawing on them.
    pub const fn canvas(self) -> Style {
        Style::new().fg(self.ink).bg(self.bg)
    }
}

/// `k` of the way from `a` to `b`. Colours without numbers cannot be mixed; the nearer one is kept.
pub fn mix(a: Color, b: Color, k: f32) -> Color {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return if k < 0.5 { a } else { b };
    };
    let k = k.clamp(0.0, 1.0);
    let part = |from: u8, to: u8| (f32::from(from) * (1.0 - k) + f32::from(to) * k).round() as u8;
    Color::Rgb(part(ar, br), part(ag, bg), part(ab, bb))
}

/// The colour `k` of the way, 0 to 1, along a run of colours.
pub fn ramp(colors: &[Color], k: f32) -> Color {
    let last = colors.len().saturating_sub(1);
    let at = k.clamp(0.0, 1.0) * last as f32;
    let index = (at as usize).min(last.saturating_sub(1));
    match (colors.get(index), colors.get(index + 1)) {
        (Some(from), Some(to)) => mix(*from, *to, at - index as f32),
        (Some(only), None) => *only,
        _ => Color::Reset,
    }
}

#[cfg(test)]
mod tests {
    use ez_protocol::Look;
    use ratatui::style::Color;

    use super::{mix, ramp};
    use crate::theme::{Hue, Palette};

    #[test]
    fn mixing_and_running_through_colours() {
        let (black, white) = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
        assert_eq!(mix(black, white, 0.5), Color::Rgb(128, 128, 128));
        assert_eq!(mix(black, white, 7.0), white);
        assert_eq!(mix(Color::Blue, Color::Red, 0.2), Color::Blue);
        let run = [black, white, black];
        assert_eq!(
            (ramp(&run, 0.0), ramp(&run, 0.5), ramp(&run, 1.0)),
            (black, white, black)
        );
        assert_eq!(ramp(&[white], 0.7), white);
    }

    #[test]
    fn only_the_brand_looks_are_lit_and_light_on_white_is_weaker() {
        let lit = |look| Palette::for_look(look).is_lit();
        assert_eq!(
            [Look::Void, Look::Paper, Look::Mono, Look::Term16].map(lit),
            [true, true, false, false]
        );
        // 34% of #5B8CFF in #050505, as the design mixes it.
        assert_eq!(
            Palette::for_look(Look::Void).glow(Hue::Acc, 0.34),
            Color::Rgb(0x22, 0x33, 0x5a)
        );
        let paper = Palette::for_look(Look::Paper);
        assert_eq!(paper.glow(Hue::Acc, 0.4), mix(paper.bg, paper.acc, 0.3));
    }
}
