//! The small parts the window is made of.

use rune::{Color, El, Icon, SpanBox, Tx, icon, rich, row, text};

use crate::look::{BODY, CODE, Look, MEDIUM, NUMBER, blend};
use crate::session::Run;
use crate::window::Window;

/// The side of an icon.
pub const ICON: f32 = 16.0;

/// A button that is only an icon.
pub fn icon_button(key: &'static str, what: &'static Icon, name: &'static str, ink: Color, look: &Look) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .size(28.0, 28.0)
        .center()
        .radius(look.corner(8.0))
        .hover_fill(look.fill2)
        .child(icon(what, ICON).color(ink))
}

/// A control with a word on it, and what follows the word.
pub fn button(key: &'static str, word: &str, look: &Look) -> El {
    worded(key, word, look.ink, look).fill(look.fill).hover_fill(look.fill2)
}

fn worded(key: &'static str, word: &str, ink: Color, look: &Look) -> El {
    row()
        .key(key)
        .role("button")
        .label(word.to_owned())
        .focusable(true)
        .h(28.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
        .press_scale(0.97)
        .child(text(word.to_owned()).font(MEDIUM).color(ink))
}

/// A button on something that floats, where the usual fill would be lost on a dark surface.
pub fn raised_button(key: &'static str, word: &str, look: &Look) -> El {
    let fill = if look.dark { look.fill2 } else { look.fill };
    worded(key, word, look.ink, look)
        .fill(fill)
        .hover_fill(blend(look.up, look.ink, 0.18))
}

/// The button most people want.
pub fn accent_button(key: &'static str, word: &str, look: &Look) -> El {
    worded(key, word, look.on_acc, look)
        .fill(look.acc)
        .hover_fill(blend(look.ink, look.acc, 0.88))
}

/// A button that stays in the background.
pub fn quiet_button(key: &'static str, word: &str, look: &Look) -> El {
    worded(key, word, look.mut_, look).hover_fill(look.fill)
}

/// Lines added and lines removed.
pub fn lines(added: u32, removed: u32, gap: f32, look: &Look) -> El {
    let plus = text(format!("+{added}")).font(NUMBER).color(look.add);
    let both = row().gap(gap).child(plus);
    if removed == 0 {
        return both;
    }
    both.child(text(format!("\u{2212}{removed}")).font(NUMBER).color(look.del))
}

/// Text in several looks that wraps at its width.
pub fn runs(all: &[Run], style: rune::TextStyle, look: &Look) -> El {
    let mut whole = String::new();
    let (mut strong, mut code) = (Vec::new(), Vec::new());
    for run in all {
        let from = whole.len();
        let (words, kept) = match run {
            Run::Plain(words) => (words, None),
            Run::Strong(words) => (words, Some(&mut strong)),
            Run::Code(words) => (words, Some(&mut code)),
        };
        whole.push_str(words);
        if let Some(kept) = kept {
            kept.push(from..whole.len());
        }
    }
    let spans = strong
        .into_iter()
        .map(|at| rune::Span::new(at.start, at.end).weight(500.0));
    let small = code.iter().map(|at| rune::Span::new(at.start, at.end).size(12.0));
    let spans = spans.chain(small).collect();
    let back = SpanBox::new().bg(look.fill).pad_x(4.0, 4.0).pad_y(2.0, 2.0).radius(4.0);
    rich(whole, spans)
        .font(style)
        .color(look.ink)
        .span_families(code.iter().map(|at| (at.clone(), CODE)))
        .span_boxes(code.iter().map(|at| (at.clone(), back)))
        .selectable(true)
}

/// How the keys for a command are written on this system.
pub fn keys(letter: char) -> String {
    if cfg!(target_os = "macos") {
        format!("\u{2318}{letter}")
    } else {
        format!("Ctrl {letter}")
    }
}

/// Does nothing yet but keeps the place of what is built later.
pub fn later(_: &mut Window, _: &mut Tx) {}

/// The text of the window.
pub fn body(words: impl Into<String>, ink: Color) -> El {
    text(words.into()).font(BODY).color(ink)
}
