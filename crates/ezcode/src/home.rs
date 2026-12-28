//! The start of a new session: one question, the prompt box in the middle, and three things to begin with.

use rune::{El, Icon, ScrollSpec, TextEdit, Tx, col, icon, row, text};

use crate::conversation::COLUMN;
use crate::look::{Look, head};
use crate::parts::{ICON, body};
use crate::window::Window;
use crate::{icons, prompt};

const IDEAS: [(&Icon, &str); 3] = [
    (&icons::FLASK, "Fix the failing test on main"),
    (&icons::BOOK, "Explain this project to me"),
    (&icons::EYE, "Review my open changes"),
];

/// The whole page.
pub fn home(window: &Window, look: &Look) -> El {
    let asks = text("What should we build?")
        .font(head(28.0, 500.0, 36.0, 0.0))
        .color(look.ink)
        .role("heading");
    let ideas = IDEAS
        .iter()
        .fold(row().w_full().flex_wrap().justify_center().gap(8.0), |all, one| {
            all.child(idea(one, look))
        });
    let middle = col()
        .w_full()
        .max_w(COLUMN)
        .child(
            row()
                .key("hello")
                .w_full()
                .justify_center()
                .pt(16.0)
                .pb(24.0)
                .child(asks),
        )
        .child(prompt::composer(window, look))
        .child(ideas.pt(24.0));
    col()
        .key("start")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .pt(24.0)
        .pb(16.0)
        .center()
        .scroll(ScrollSpec::default())
        .child(middle)
}

fn idea((sign, words): &(&'static Icon, &'static str), look: &Look) -> El {
    let words = *words;
    row()
        .key(words)
        .role("button")
        .label(words)
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(16.0)
        .fill(look.up)
        .hover_fill(look.fill)
        .box_shadow(look.ring())
        .child(icon(*sign, ICON).color(look.mut_))
        .child(body(words, look.ink))
        .on_press(move |window: &mut Window, tx: &mut Tx| {
            window.typed = TextEdit::new(words);
            tx.focus("message", false);
        })
}
