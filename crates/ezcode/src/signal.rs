//! The signal between ez and a provider: what was sent, as bars, and how far it came.

use rune::{Color, Easing, El, Shape, canvas_with, icon, row, text};

use crate::icons;
use crate::look::{Look, blend, head};

/// A bar's width.
const BAR: f32 = 3.0;
/// How long the signal takes from one side to the other, in seconds.
const TRIP: f64 = 1.6;
const EASE: Easing = Easing::cubic(0.42, 0.0, 0.58, 1.0);

/// How far a signal came.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Signal {
    /// Nothing is sent yet.
    Idle,
    /// It is on its way, at this time. Without one it stands still.
    Sent(Option<f64>),
    /// It arrived.
    Arrived,
    /// It was turned away.
    Refused,
    /// It faded out: nobody was there.
    Lost,
}

/// What a signal is about, which decides its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// A connection you are making.
    Connection,
    /// An error.
    Error,
}

/// How a bar is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Bar {
    /// The signal is not here.
    Off,
    /// It is passing, with this much of its light.
    Passing(f32),
    /// It got here on its way to the other side.
    Lit,
    /// It got here and grew weaker.
    Went,
    /// Here it was turned away.
    End,
}

/// The signal as `bars` bars that stand at most `high` points high.
pub fn signal(signal: Signal, about: About, bars: u32, high: f32, look: &Look) -> El {
    let (off, del, acc, base) = (look.off, look.del, look.acc, blend(look.up, look.ink, 0.58));
    canvas_with(move |[wide, _], _| {
        let gap = (wide - BAR) / (bars - 1) as f32;
        (0..bars).fold(Shape::new(), |shape, at| {
            let along = (at as f32 + 0.5) / bars as f32;
            let (share, bar) = bar(signal, along, at);
            let ink = match (bar, about) {
                (Bar::Off, _) => off,
                (Bar::Passing(light), _) => blend(off, acc, light),
                (Bar::Lit, About::Connection) => blend(base, acc, along),
                (Bar::Went, About::Connection) => base,
                (Bar::Lit | Bar::Went, About::Error) => blend(base, del, (0.3 + along * 1.1).min(1.0)),
                (Bar::End, _) => del,
            };
            let tall = share.min(1.0) * high;
            shape.rounded_rect([at as f32 * gap, (high - tall) / 2.0, BAR, tall], BAR / 2.0, ink)
        })
    })
    .grow(1.0)
    .h(high)
}

/// How high a bar stands, as a share of the whole, and how it is drawn.
fn bar(signal: Signal, along: f32, at: u32) -> (f32, Bar) {
    match signal {
        Signal::Idle => (0.14, Bar::Off),
        Signal::Sent(None) => (0.3 + 0.5 * noise(at), Bar::Off),
        Signal::Sent(Some(now)) => {
            let light = passing(now, along);
            ((0.3 + 0.5 * noise(at)) * (0.3 + 0.7 * light), Bar::Passing(light))
        }
        Signal::Arrived => {
            let wave = (std::f32::consts::PI * (0.12 + 0.76 * along)).sin();
            (0.3 + 0.7 * noise(at) * wave, Bar::Lit)
        }
        Signal::Refused if along < 0.6 => (0.3 + 0.65 * noise(at), Bar::Lit),
        Signal::Refused if along < 0.63 => (1.0, Bar::End),
        Signal::Refused => (0.14, Bar::Off),
        Signal::Lost => {
            let left = 0.8 * (1.0 - along * 1.7) * (0.4 + 0.6 * noise(at));
            (left.max(0.14), if along < 0.55 { Bar::Went } else { Bar::Off })
        }
    }
}

/// How much of its light a passing signal gives to a place, from nothing to one.
fn passing(now: f64, along: f32) -> f32 {
    let trip = 1.0 - (now / TRIP + f64::from(along)).fract() as f32;
    if trip < 0.25 {
        EASE.eval(trip / 0.25)
    } else if trip < 0.55 {
        1.0 - EASE.eval((trip - 0.25) / 0.3)
    } else {
        0.0
    }
}

/// A height that looks like chance and is the same each time.
fn noise(at: u32) -> f32 {
    ((f64::from(at) * 12.9898).sin() * 43758.5453).abs().fract() as f32
}

/// One side of a connection: two letters, or the globe for a server without a name.
pub fn tile(letters: Option<&str>, ink: Color, fill: Color, look: &Look) -> El {
    let sign = match letters {
        Some(letters) => text(letters.to_owned()).font(head(16.0, 500.0, 16.0, 0.0)).color(ink),
        None => icon(&icons::GLOBE, 18.0).color(ink),
    };
    row()
        .size(40.0, 40.0)
        .center()
        .radius(look.corner(12.0))
        .fill(fill)
        .child(sign)
}

#[cfg(test)]
mod tests {
    use super::{Bar, Signal, bar, passing};

    #[test]
    fn a_signal_stops_where_it_was_turned_away() {
        assert_eq!(bar(Signal::Refused, 0.5, 3).1, Bar::Lit);
        assert_eq!(bar(Signal::Refused, 0.61, 3), (1.0, Bar::End));
        assert_eq!(bar(Signal::Refused, 0.9, 3), (0.14, Bar::Off));
    }

    #[test]
    fn a_signal_on_its_way_goes_from_ez_to_the_provider() {
        let brightest = |now: f64| {
            (0..100).fold((0, 0.0), |best, at| {
                let light = passing(now, at as f32 / 100.0);
                if light > best.1 { (at, light) } else { best }
            })
        };
        assert!(brightest(0.4).0 > 0);
        assert_ne!(brightest(0.4).0, brightest(0.8).0);
    }
}
