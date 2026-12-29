//! What went wrong in a session, and what helps.

use ez_protocol::ErrorCause;
use rune::{Color, El, Shape, canvas_with, col, row, text};

use crate::dots;
use crate::look::{Look, TITLE, blend, ring};
use crate::menu::Menu;
use crate::offers::initials;
use crate::parts::{body, ink_button, quiet_button, raised_button};
use crate::session::{Again, Seconds, Trouble};
use crate::signal::{About, Signal, signal, tile};
use crate::window::Window;

/// The bars between ez and the provider, and how high they stand.
const BARS: u32 = 56;
const HIGH: f32 = 32.0;

/// What went wrong, and a way on when there is one.
pub fn trouble(trouble: &Trouble, window: &Window, look: &Look) -> El {
    let Some(provider) = &trouble.provider else {
        return plain(trouble, look);
    };
    let name = window.name_of(provider);
    let (stopped, title) = match trouble.cause {
        ErrorCause::Key => (Signal::Refused, format!("{name} refused your key")),
        ErrorCause::Plan => (Signal::Refused, format!("Your plan or quota at {name} is used up")),
        ErrorCause::NoAnswer => (Signal::Lost, format!("{name} did not answer")),
        ErrorCause::Other => return plain(trouble, look),
    };
    let ez =
        tile(Some("ez"), Color::srgb(0xffffff), Color::srgb(0x0e0e10), look).box_shadow(ring(Color::srgba(0xffffff14)));
    let other = tile(Some(&initials(&name)), look.del, blend(look.up, look.del, 0.13), look);
    let link = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .mt(4.0)
        .mb(16.0)
        .child(ez)
        .child(signal(stopped, About::Error, BARS, HIGH, look))
        .child(other);
    let models = raised_button("models", "Choose another model", look);
    let buttons = row()
        .flex_wrap()
        .gap(8.0)
        .mt(16.0)
        .child(way_on(trouble, provider, look))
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

/// The wait before a provider is asked again: one bar for each second, and each goes out as it passes.
pub fn again(wait: &Again, window: &Window, look: &Look) -> El {
    let name = wait
        .provider
        .as_deref()
        .map_or_else(|| "The provider".to_owned(), |id| window.name_of(id));
    let what = if wait.answered { "is busy" } else { "did not answer" };
    let left = (wait.until - window.seconds).clamp(0, wait.wait);
    let line = row().role("status").w_full().min_h(28.0).gap(8.0).center_y();
    let line = line.child(dots::working(window.tick, look.dots()));
    if left == 0 {
        return line.child(
            body(format!("{name} {what}. Trying again"), look.mut_)
                .wrap()
                .max_w_frac(0.8),
        );
    }
    let words = format!("{name} {what}. Trying again in {left} s");
    let now = quiet_button("try-now", "Try now", look).on_press(|window: &mut Window| window.try_now());
    line.child(body(words, look.mut_).wrap().max_w_frac(0.8))
        .child(count(wait.wait, left, look))
        .child(now)
}

/// The seconds that are left, out of all of them: one bar for each second, which goes out as it passes.
fn count(all: Seconds, left: Seconds, look: &Look) -> El {
    let all = all.max(1);
    let (on, off) = (look.ink, look.off);
    canvas_with(move |[wide, _], _| {
        let gap = if all <= 30 {
            3.0
        } else {
            ((wide - all as f32) / (all - 1) as f32).clamp(0.0, 3.0)
        };
        let bar = ((wide - gap * (all - 1) as f32) / all as f32).clamp(0.5, 3.0);
        (0..all).fold(Shape::new(), |shape, place| {
            let (high, ink) = if place < left { (12.0, on) } else { (4.8, off) };
            shape.rounded_rect([place as f32 * (bar + gap), (12.0 - high) / 2.0, bar, high], 2.0, ink)
        })
    })
    .grow(1.0)
    .min_w(0.0)
    .h(12.0)
}

/// The button that helps most. A key that was refused is changed first, and then tried.
fn way_on(trouble: &Trouble, provider: &str, look: &Look) -> El {
    if !trouble.wants_key {
        return ink_button("again", "Try again", look).on_press(|window: &mut Window| window.try_again());
    }
    let provider = provider.to_owned();
    ink_button("change-key", "Change the key", look)
        .on_press(move |window: &mut Window| window.connect_to(Some(&provider)))
}

/// Trouble that has nothing to do with a provider: only the words.
fn plain(trouble: &Trouble, look: &Look) -> El {
    let said = body(trouble.words.clone(), look.del).wrap().selectable(true);
    let all = col().role("alert").w_full().gap(8.0).items_start().child(said);
    let all = match &trouble.provider {
        Some(provider) if trouble.wants_key => {
            let provider = provider.clone();
            let add = raised_button("add-key", "Add the key", look);
            return all.child(add.on_press(move |window: &mut Window| window.connect_to(Some(&provider))));
        }
        _ => all,
    };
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
