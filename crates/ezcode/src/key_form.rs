//! The form of a provider: its key, for a server of your own also its name and address, and what it said.

use rune::{Color, El, Shadow, TextEdit, Tx, col, el, icon, row, secret_input, text_input};

use ez_protocol::KeyCheck;

use crate::background::Clear;
use crate::connect::{Form, Said, host};
use crate::look::{BODY, Look, blend, ring};
use crate::offers::initials;
use crate::parts::{ICON, accent_button, body, icon_button, quiet_button};
use crate::providers::top;
use crate::signal::{About, Signal, signal, tile};
use crate::window::Window;
use crate::{dots, icons};

/// The bars between ez and the provider, and how high they stand.
const BARS: u32 = 48;
const HIGH: f32 = 40.0;
/// How high the part with the signal is.
const LINK: f32 = 112.0;
/// How strong the light behind it is.
const LIGHT: f32 = 0.42;

/// The whole sheet.
pub fn sheet(form: &Form, window: &Window, look: &Look) -> El {
    let title = match &form.provider {
        Some(provider) => format!("Connect {}", provider.name),
        None => "Another server".to_owned(),
    };
    let back = icon_button("back", &icons::LEFT, "Back to providers", look.mut_, look)
        .on_press(|window: &mut Window| window.connect.form = None);
    col()
        .w_full()
        .child(top(Some(back), &title, look))
        .child(link(form, window, look))
        .child(fields(form, window, look))
        .child(foot(form, look))
}

/// ez on the left, the provider on the right, and the living light behind them.
fn link(form: &Form, window: &Window, look: &Look) -> El {
    let (sent, side) = match form.said() {
        Said::Nothing | Said::Wrong(_) => (Signal::Idle, Side::Waits),
        Said::Asked => (Signal::Sent(window.moment()), Side::Waits),
        Said::Heard(KeyCheck::Works | KeyCheck::Open) | Said::Saving => (Signal::Arrived, Side::Lit),
        Said::Heard(KeyCheck::Refused(_)) => (Signal::Refused, Side::Refuses),
        Said::Heard(KeyCheck::Unknown(_)) => (Signal::Lost, Side::Waits),
    };
    let (ink, fill) = match side {
        Side::Waits => (look.mut_, look.fill2),
        Side::Lit => (look.acc, blend(look.up, look.acc, 0.16)),
        Side::Refuses => (look.del, blend(look.up, look.del, 0.13)),
    };
    let edge = Shadow {
        spread: 4.0,
        ..ring(look.up)
    };
    let letters = form.provider.as_ref().map(|provider| initials(&provider.name));
    let other = tile(letters.as_deref(), ink, blend(look.up, fill.alpha(1.0), fill.a), look);
    let other = match side {
        Side::Lit => other.box_shadow(Shadow {
            blur: 28.0,
            spread: 6.0,
            ..ring(look.acc.alpha(0.34))
        }),
        Side::Waits | Side::Refuses => other,
    };
    const FAR: [f32; 4] = [-999.0, -999.0, -998.0, -998.0];
    let nothing = Clear { text: FAR, prompt: FAR };
    let light = window.background.shader(look, nothing, LIGHT).map(|shader| {
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .shader(shader)
            .mask_fade_y(LINK * 0.3, LINK * 0.4)
    });
    let line = row()
        .w_full()
        .h(LINK)
        .px(24.0)
        .gap(16.0)
        .center_y()
        .child(tile(Some("ez"), Color::srgb(0x5b8cff), Color::srgb(0x0e0e10), look).box_shadow(edge))
        .child(signal(sent, About::Connection, BARS, HIGH, look))
        .child(other.box_shadow(edge));
    el().w_full().h(LINK).clip_rounded(0.0).children(light).child(line)
}

/// How the other side stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Waits,
    Lit,
    Refuses,
}

fn fields(form: &Form, window: &Window, look: &Look) -> El {
    let mut all = col().w_full().pt(8.0).px(24.0).pb(24.0).gap(16.0);
    if form.provider.is_none() {
        let name = text_input(&form.name, BODY)
            .key("server-name")
            .autofocus()
            .on_edit_opt(|window: &mut Window| window.connect.form.as_mut().map(|form| &mut form.name))
            .on_submit(|window: &mut Window, tx: &mut Tx| window.send_form(tx));
        all = all.child(field("Name", name, false, look));
    }
    if let Some(address) = &form.address {
        all = all.child(field("Address", address_field(address, form), false, look));
    }
    let key = secret_input(&form.key, BODY)
        .key("provider-key")
        .on_secret_edit_opt(|window: &mut Window| window.connect.form.as_mut().map(|form| &mut form.key))
        .on_submit(|window: &mut Window, tx: &mut Tx| window.send_form(tx));
    let (key, hint) = if form.address.is_some() {
        (key, "Leave it empty if the server needs none")
    } else if form.keyless() {
        (key.autofocus(), "Runs on this computer. No key is needed")
    } else {
        (key.autofocus(), "Paste your key")
    };
    let refused = matches!(form.said(), Said::Heard(KeyCheck::Refused(_)));
    all.child(field("Key", key.placeholder(hint, look.mut_), refused, look))
        .child(says(form, window, look))
}

fn address_field(address: &TextEdit, form: &Form) -> El {
    let field = text_input(address, BODY).key("server-address");
    let field = if form.provider.is_some() {
        field.autofocus()
    } else {
        field
    };
    field
        .on_edit_opt(|window: &mut Window| window.connect.form.as_mut().and_then(|form| form.address.as_mut()))
        .on_submit(|window: &mut Window, tx: &mut Tx| window.send_form(tx))
}

fn field(name: &'static str, input: El, refused: bool, look: &Look) -> El {
    let input = input
        .label(name)
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .grow(1.0)
        .min_w(0.0);
    let bed = row()
        .w_full()
        .h(32.0)
        .px(12.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(if look.dark { look.fill2 } else { look.fill })
        .child(input);
    let bed = if refused {
        bed.box_shadow(Shadow {
            inset: true,
            ..ring(look.del)
        })
    } else {
        bed
    };
    col().w_full().gap(4.0).child(body(name, look.mut_)).child(bed)
}

/// The line under the fields: what the provider said, or what happens with the key.
fn says(form: &Form, window: &Window, look: &Look) -> El {
    let words = words(form);
    let sign = match form.said() {
        Said::Nothing | Said::Heard(KeyCheck::Open) => None,
        Said::Asked | Said::Saving => Some(dots::working(window.tick, look.dots())),
        Said::Wrong(_) | Said::Heard(KeyCheck::Refused(_)) => Some(icon(&icons::CLOSE, ICON).color(look.del)),
        Said::Heard(KeyCheck::Works) => Some(icon(&icons::CHECK, ICON).color(look.acc)),
        Said::Heard(KeyCheck::Unknown(_)) => Some(icon(&icons::WARN, ICON).color(look.mut_)),
    };
    let sign = sign.map(|sign| row().w(ICON).h(20.0).center().child(sign));
    row()
        .key("says")
        .role("status")
        .label(words.clone())
        .w_full()
        .gap(8.0)
        .items_start()
        .children(sign)
        .child(body(words, look.mut_).grow(1.0).min_w(0.0).wrap_anywhere())
}

fn words(form: &Form) -> String {
    let name = match &form.provider {
        Some(provider) => provider.name.clone(),
        None => form.name.text.trim().to_owned(),
    };
    let with_key = !form.key.is_empty();
    match form.said() {
        Said::Nothing if form.keyless() => "Runs on this computer. No key is needed.".to_owned(),
        Said::Nothing => match form.provider.as_ref().and_then(|provider| provider.address.as_ref()) {
            Some(address) => format!(
                "Kept in your keychain, sent only to {}, never shown again.",
                host(address)
            ),
            None => "ez asks this address for its models.".to_owned(),
        },
        Said::Wrong(words) => words.clone(),
        Said::Asked => format!("Asking {name}\u{2026}"),
        Said::Saving => "Saving the key in your keychain\u{2026}".to_owned(),
        Said::Heard(KeyCheck::Works) if with_key => "The key works.".to_owned(),
        Said::Heard(KeyCheck::Works | KeyCheck::Open) if !with_key => format!("{name} answers without a key."),
        Said::Heard(KeyCheck::Works | KeyCheck::Open) => {
            format!("{name} answers without a key too, so your first message will tell if it works.")
        }
        Said::Heard(KeyCheck::Refused(status)) if with_key => {
            format!("{name} refused this key ({status}). Paste it again.")
        }
        Said::Heard(KeyCheck::Refused(status)) => format!("{name} wants a key ({status})."),
        Said::Heard(KeyCheck::Unknown(why)) if with_key => {
            format!("Could not ask {name}: {why}. You can save the key anyway.")
        }
        Said::Heard(KeyCheck::Unknown(why)) => format!("Could not ask {name}: {why}. You can save it anyway."),
    }
}

fn foot(form: &Form, look: &Look) -> El {
    let page = form.provider.as_ref().and_then(|provider| provider.page.clone());
    let page = page.map(|page| {
        quiet_button("key-page", "Get a key", look)
            .child(icon(&icons::OUT, 14.0).color(look.mut_))
            .on_press(move |window: &mut Window, tx: &mut Tx| {
                if tx.open_url(&page).is_err() {
                    window.say("The page could not be opened".to_owned(), true, tx);
                }
            })
    });
    let word = match form.said() {
        Said::Heard(KeyCheck::Works | KeyCheck::Open) | Said::Saving => "Save",
        Said::Heard(KeyCheck::Unknown(_)) => "Save anyway",
        Said::Nothing | Said::Wrong(_) | Said::Asked | Said::Heard(KeyCheck::Refused(_)) => "Connect",
    };
    let send = if form.is_ready() {
        accent_button("send-form", word, look).on_press(|window: &mut Window, tx: &mut Tx| window.send_form(tx))
    } else {
        let mut pale = *look;
        pale.on_acc = blend(look.up, look.on_acc, 0.45);
        let fill = blend(look.up, look.acc, 0.45);
        accent_button("send-form", word, &pale)
            .fill(fill)
            .hover_fill(fill)
            .press_scale(1.0)
            .disabled(true)
    };
    row()
        .w_full()
        .h(56.0)
        .px(24.0)
        .gap(8.0)
        .center_y()
        .child(el().absolute(0.0, 0.0).w_full().h(1.0).fill(look.hair))
        .children(page)
        .child(el().grow(1.0))
        .child(send)
}
