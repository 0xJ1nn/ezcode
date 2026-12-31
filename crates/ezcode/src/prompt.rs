//! The prompt box: the settings first, then the text. A flat sheet that floats over the light.

use rune::{El, HasPopup, Icon, col, el, icon, row, text, text_input};

use crate::connect::NoModels;
use crate::conversation::COLUMN;
use crate::look::{BODY, Look, MEDIUM, TYPED, blend};
use crate::menu::Menu;
use crate::parts::{ICON, icon_button, later};
use crate::shine::{Shine, hop};
use crate::window::Window;
use crate::{icons, words};

/// The prompt box and the space around it, under a conversation.
pub fn dock(window: &Window, look: &Look) -> El {
    col()
        .w_full()
        .pt(12.0)
        .px(24.0)
        .pb(24.0)
        .items_center()
        .child(composer(window, look))
}

/// The prompt box.
pub fn composer(window: &Window, look: &Look) -> El {
    let on = blend(look.up, look.ink, 0.78);
    let faint = look.ink.alpha(0.09);
    let choices = &window.choices;
    let settings = row().w_full().gap(4.0).center_y().pb(8.0);
    let settings = if window.shown.is_none() {
        let name = window
            .project
            .as_deref()
            .map_or_else(|| "Choose a folder".to_owned(), words::folder);
        settings.child(setting(Menu::Project, &icons::FOLDER, "Project", &name, window, look))
    } else {
        settings
    };
    let mode = words::mode(choices.mode).0;
    let settings = settings.child(setting(
        Menu::Mode,
        &icons::SHIELD,
        "What it may do",
        mode,
        window,
        look,
    ));
    let settings = match &choices.crew {
        Some(crew) => settings.child(
            chip("crew", &format!("Who works on it: {crew}"), false, look)
                .child(sign(&icons::CREW, on))
                .child(word(crew, on))
                .child(down(on))
                .on_press(later),
        ),
        None => settings,
    };
    let settings = settings.child(el().grow(1.0));
    let shade = |menu| if window.menu == Some(menu) { look.ink } else { on };
    let settings = settings.child(model(window, shade(Menu::Model), look));
    let settings = if choices.levels.is_empty() {
        settings
    } else {
        settings.child(effort(window, shade(Menu::Effort), look))
    };
    let add = icon_button("attach", &icons::PLUS, "Attach files", on, look)
        .on_press(|window: &mut Window, tx: &mut rune::Tx| window.attach(tx));
    let line = row()
        .w_full()
        .pt(11.0)
        .pl(4.0)
        .gap(8.0)
        .center_y()
        .child(add)
        .child(field(window, on, look));
    let line = if window.whole {
        line.child(icon_button("speak", &icons::MIC, "Speak", on, look).on_press(later))
    } else {
        line
    };
    let [near, far] = look.floats();
    col()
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
        .child(line.child(send(window, look)))
}

fn field(window: &Window, on: rune::Color, look: &Look) -> El {
    text_input(&window.typed, TYPED)
        .key("message")
        .label("Message")
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .placeholder(window.hint(), on)
        .grow(1.0)
        .min_w(0.0)
        .max_h(180.0)
        .on_edit(|window: &mut Window| &mut window.typed)
        // The field keeps Escape for itself, and here it stops the work.
        .on_key_preview(|window: &mut Window, key, _: &mut rune::Tx| window.stop_on(key))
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

fn chip(key: &'static str, name: &str, open: bool, look: &Look) -> El {
    let faint = look.ink.alpha(0.09);
    let all = row()
        .key(key)
        .role("button")
        .label(name.to_owned())
        .expanded(open)
        .focusable(true)
        .hover_group()
        .h(28.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(faint);
    if open { all.fill(faint) } else { all }
}

/// A chip that opens a menu.
fn opens(menu: Menu, name: &str, window: &Window, look: &Look) -> El {
    let kind = if menu == Menu::Effort {
        HasPopup::Dialog
    } else {
        HasPopup::Menu
    };
    chip(menu.opener(), name, window.menu == Some(menu), look)
        .has_popup(kind)
        .on_press(move |window: &mut Window| window.open_menu(menu))
}

fn setting(menu: Menu, what: &'static Icon, name: &str, chosen: &str, window: &Window, look: &Look) -> El {
    let open = window.menu == Some(menu);
    let on = if open { look.ink } else { blend(look.up, look.ink, 0.78) };
    opens(menu, &format!("{name}: {chosen}"), window, look)
        .child(sign(what, on).group_color(look.ink))
        .child(word(chosen, on).group_color(look.ink))
        .child(down(on).group_color(look.ink))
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

fn model(window: &Window, on: rune::Color, look: &Look) -> El {
    let choices = &window.choices;
    if choices.model.is_empty() {
        let says = if window.connect.none == NoModels::Loading {
            "Loading\u{2026}"
        } else {
            "Choose a model"
        };
        return opens(Menu::Model, "Model: none yet", window, look)
            .child(word(says, look.ink))
            .child(down(on));
    }
    let both = format!("{} {}", choices.model, choices.provider);
    let name = rune::Span::new(0, choices.model.len()).weight(500.0).color(look.ink);
    let both = rune::rich(both, vec![name]).font(BODY).color(on).truncate();
    let name = format!("Model: {}, {}", choices.model, choices.provider);
    opens(Menu::Model, &name, window, look)
        .shrink()
        .min_w(0.0)
        .child(both)
        .child(down(on))
}

/// One bar for each level the model has. On its highest they take the accent and dance, and the name shines.
fn effort(window: &Window, on: rune::Color, look: &Look) -> El {
    let choices = &window.choices;
    let (place, levels) = (choices.place(), choices.levels.len());
    let top = choices.at_the_top();
    let lit = if top { look.acc } else { look.ink };
    let now = window.moment().filter(|_| top);
    let bars = (0..levels).fold(row().h(12.0).gap(2.0).items_end(), |all, one| {
        let high = 12.0 * (one + 1) as f32 / levels as f32;
        let high = now.map_or(high, |now| high * hop(one, now));
        all.child(
            el().size(3.0, high)
                .radius(2.0)
                .fill(if one <= place { lit } else { look.off }),
        )
    });
    let name = choices.level().map_or("", |level| words::effort(level).0);
    let shown = now.map_or_else(
        || text(name).font(MEDIUM).color(look.ink),
        |now| Shine::top(look).over(name, MEDIUM, now),
    );
    opens(Menu::Effort, &format!("Effort: {name}"), window, look)
        .child(bars)
        .child(shown)
        .child(down(on))
}
