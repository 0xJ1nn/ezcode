//! What went wrong in a session, and what helps.

use ez_protocol::ErrorCause;
use rune::{Color, El, Shape, canvas_with, col, row, text};

use crate::look::{Look, TITLE, blend, head, ring};
use crate::menu::Menu;
use crate::offers::{initials, provider_name};
use crate::parts::{body, ink_button, raised_button};
use crate::session::Trouble;
use crate::window::Window;

/// The bars between ez and the provider, and how high they stand.
const BARS: u32 = 56;
const HIGH: f32 = 32.0;

/// How a signal ends before it arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Broken {
    /// It fades out: nobody was there.
    Lost,
    /// It is turned away.
    Refused,
}

/// What went wrong, and a way on when there is one.
pub fn trouble(trouble: &Trouble, window: &Window, look: &Look) -> El {
    let Some(provider) = &trouble.provider else {
        return plain(trouble, look);
    };
    let name = match &window.live {
        Some(live) => provider_name(&live.models, provider),
        None => provider.clone(),
    };
    let (broken, title) = match trouble.cause {
        ErrorCause::Key => (Broken::Refused, format!("{name} refused your key")),
        ErrorCause::Plan => (Broken::Refused, format!("Your plan or quota at {name} is used up")),
        ErrorCause::NoAnswer => (Broken::Lost, format!("{name} did not answer")),
        ErrorCause::Other => return plain(trouble, look),
    };
    let ez = tile("ez", Color::srgb(0xffffff), Color::srgb(0x0e0e10), look).box_shadow(ring(Color::srgba(0xffffff14)));
    let other = tile(&initials(&name), look.del, blend(look.up, look.del, 0.13), look);
    let link = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .mt(4.0)
        .mb(16.0)
        .child(ez)
        .child(signal(broken, look))
        .child(other);
    let models = raised_button("models", "Choose another model", look);
    let buttons = row()
        .flex_wrap()
        .gap(8.0)
        .mt(16.0)
        .child(ink_button("again", "Try again", look).on_press(|window: &mut Window| window.try_again()))
        .child(models.on_press(|window: &mut Window| window.open_menu(Menu::Model)));
    let [near, far] = look.floats();
    col()
        .role("alert")
        .label(title.clone())
        .w_full()
        .padding(16.0)
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(far)
        .box_shadow(near)
        .box_shadow(look.ring())
        .child(link)
        .child(text(title).font(TITLE).color(look.ink).wrap_anywhere())
        .child(
            body(sentence(&trouble.words), look.mut_)
                .wrap_anywhere()
                .selectable(true)
                .mt(4.0),
        )
        .child(buttons)
}

/// Trouble that has nothing to do with a provider: only the words.
fn plain(trouble: &Trouble, look: &Look) -> El {
    let said = body(trouble.words.clone(), look.del).wrap().selectable(true);
    let all = col().role("alert").w_full().gap(8.0).items_start().child(said);
    if !trouble.again {
        return all;
    }
    all.child(raised_button("again", "Try again", look).on_press(|window: &mut Window| window.try_again()))
}

/// The words with a capital at the start and a full stop at the end.
fn sentence(words: &str) -> String {
    let words = words.trim();
    let mut letters = words.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let end = if words.ends_with(['.', '!', '?', '\u{2026}']) {
        ""
    } else {
        "."
    };
    format!("{}{}{end}", first.to_uppercase(), letters.as_str())
}

/// One side of a connection.
fn tile(name: &str, ink: Color, fill: Color, look: &Look) -> El {
    row()
        .size(40.0, 40.0)
        .center()
        .radius(look.corner(12.0))
        .fill(fill)
        .child(text(name.to_owned()).font(head(16.0, 500.0, 16.0, 0.0)).color(ink))
}

/// What was sent, as bars, up to where it stopped.
fn signal(broken: Broken, look: &Look) -> El {
    let (off, del, base) = (look.off, look.del, blend(look.up, look.ink, 0.58));
    canvas_with(move |[wide, _], _| {
        const BAR: f32 = 3.0;
        let gap = (wide - BAR) / (BARS - 1) as f32;
        (0..BARS).fold(Shape::new(), |shape, at| {
            let along = (at as f32 + 0.5) / BARS as f32;
            let (share, stopped) = bar(broken, along, at);
            let red = blend(base, del, (0.3 + along * 1.1).min(1.0));
            let ink = match stopped {
                Reached::Yes => red,
                Reached::End => del,
                Reached::No => off,
            };
            let high = share.min(1.0) * HIGH;
            shape.rounded_rect([at as f32 * gap, (HIGH - high) / 2.0, BAR, high], BAR / 2.0, ink)
        })
    })
    .grow(1.0)
    .h(HIGH)
}

/// Whether the signal came as far as a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reached {
    Yes,
    /// Here it was turned away.
    End,
    No,
}

/// How high a bar stands, as a share of the whole, and whether the signal reached it.
fn bar(broken: Broken, along: f32, at: u32) -> (f32, Reached) {
    match broken {
        Broken::Lost => {
            let left = 0.8 * (1.0 - along * 1.7) * (0.4 + 0.6 * noise(at));
            let reached = if along < 0.55 { Reached::Yes } else { Reached::No };
            (left.max(0.14), reached)
        }
        Broken::Refused if along < 0.6 => (0.3 + 0.65 * noise(at), Reached::Yes),
        Broken::Refused if along < 0.63 => (1.0, Reached::End),
        Broken::Refused => (0.14, Reached::No),
    }
}

/// A height that looks like chance and is the same each time.
fn noise(at: u32) -> f32 {
    ((f64::from(at) * 12.9898).sin() * 43758.5453).abs().fract() as f32
}

#[cfg(test)]
mod tests {
    use super::sentence;

    #[test]
    fn the_words_read_as_a_sentence() {
        assert_eq!(sentence("the acme key was refused"), "The acme key was refused.");
        assert_eq!(sentence("Slow down!"), "Slow down!");
        assert_eq!(sentence(" "), "");
    }
}
