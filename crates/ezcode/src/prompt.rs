//! The prompt box: the settings first, then the text. A flat sheet that floats over the light.

use rune::{El, Icon, col, el, icon, row, text, text_input};

use crate::conversation::COLUMN;
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, TYPED, blend};
use crate::parts::{ICON, icon_button, later};
use crate::session::Choices;
use crate::shine::{Shine, hop};
use crate::window::Window;

/// The prompt box and the space around it.
pub fn dock(window: &Window, look: &Look) -> El {
    let on = blend(look.up, look.ink, 0.78);
    let faint = look.ink.alpha(0.09);
    let choices = &window.choices;
    let settings = row()
        .w_full()
        .gap(4.0)
        .center_y()
        .pb(8.0)
        .child(
            chip("mode", &format!("What it may do: {}", choices.mode), look)
                .child(sign(&icons::SHIELD, on))
                .child(word(&choices.mode, on))
                .child(down(on)),
        )
        .child(
            chip("crew", &format!("Who works on it: {}", choices.crew), look)
                .child(sign(&icons::CREW, on))
                .child(word(&choices.crew, on))
                .child(down(on)),
        )
        .child(el().grow(1.0))
        .child(model(choices, on, look))
        .child(effort(choices, window.moment(), on, look));
    let add = icon_button("attach", &icons::PLUS, "Attach files", on, look).on_press(later);
    let speak = icon_button("speak", &icons::MIC, "Speak", on, look).on_press(later);
    let line = row()
        .w_full()
        .pt(11.0)
        .pl(4.0)
        .gap(8.0)
        .center_y()
        .child(add)
        .child(field(window, on, look))
        .child(speak);
    let [near, far] = look.floats();
    let sheet = col()
        .key("prompt-box")
        .w_full()
        .max_w(COLUMN)
        .pt(8.0)
        .px(10.0)
        .pb(10.0)
        .radius(20.0)
        .fill(look.up.alpha(0.82))
        .box_shadow(far)
        .box_shadow(near)
        .box_shadow(look.ring())
        .shadow_outside()
        .child(settings)
        .child(el().w_full().h(1.0).fill(faint))
        .child(line.child(send(window, look)));
    col().w_full().pt(12.0).px(24.0).pb(24.0).items_center().child(sheet)
}

fn field(window: &Window, on: rune::Color, look: &Look) -> El {
    text_input(&window.typed, TYPED)
        .key("message")
        .label("Message")
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .placeholder(window.hint.clone(), on)
        .grow(1.0)
        .min_w(0.0)
        .max_h(180.0)
        .on_edit(|window: &mut Window| &mut window.typed)
        .on_submit(|window: &mut Window, tx| window.send(tx))
}

fn send(window: &Window, look: &Look) -> El {
    let empty = window.typed.text.trim().is_empty();
    let (back, ink) = if empty {
        (look.ink.alpha(0.09), blend(look.up, look.ink, 0.78))
    } else {
        (look.acc, look.on_acc)
    };
    row()
        .key("send")
        .role("button")
        .label("Send")
        .focusable(true)
        .size(36.0, 36.0)
        .center()
        .radius(18.0)
        .fill(back)
        .press_scale(0.94)
        .child(icon(&icons::UP, ICON).color(ink))
        .on_press(|window: &mut Window, tx: &mut rune::Tx| window.send(tx))
}

fn chip(key: &'static str, name: &str, look: &Look) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .h(28.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(8.0)
        .hover_fill(look.ink.alpha(0.09))
        .on_press(later)
}

fn sign(what: &'static Icon, ink: rune::Color) -> El {
    icon(what, ICON).color(ink)
}

fn down(ink: rune::Color) -> El {
    icon(&icons::DOWN, 12.0).color(ink)
}

fn word(words: &str, ink: rune::Color) -> El {
    text(words.to_owned()).font(BODY).color(ink)
}

fn model(choices: &Choices, on: rune::Color, look: &Look) -> El {
    let both = format!("{} {}", choices.model, choices.provider);
    let name = rune::Span::new(0, choices.model.len()).weight(500.0).color(look.ink);
    let both = rune::rich(both, vec![name]).font(BODY).color(on).truncate();
    chip(
        "model",
        &format!("Model: {}, {}", choices.model, choices.provider),
        look,
    )
    .shrink()
    .child(both)
    .child(down(on))
}

/// One bar for each level the model has. On its highest they take the accent and dance, and the name shines.
fn effort(choices: &Choices, now: Option<f64>, on: rune::Color, look: &Look) -> El {
    let (level, levels) = choices.level;
    let top = choices.at_the_top();
    let lit = if top { look.acc } else { look.ink };
    let now = now.filter(|_| top);
    let bars = (1..=levels).fold(row().h(12.0).gap(2.0).items_end(), |all, one| {
        let high = 12.0 * f32::from(one) / f32::from(levels);
        let high = now.map_or(high, |now| high * hop(one - 1, now));
        all.child(
            el().size(3.0, high)
                .radius(2.0)
                .fill(if one <= level { lit } else { look.off }),
        )
    });
    let shine = Shine {
        ink: look.ink,
        light: look.acc,
        half: 0.16,
        every: 3.0,
    };
    let name = now.map_or_else(
        || text(choices.effort.clone()).font(MEDIUM).color(look.ink),
        |now| shine.over(&choices.effort, MEDIUM, now),
    );
    chip("effort", &format!("Effort: {}", choices.effort), look)
        .child(bars)
        .child(name)
        .child(down(on))
}
