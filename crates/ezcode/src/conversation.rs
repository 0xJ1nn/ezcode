//! The conversation: one column with one left edge. Only the parts in view are built, however long it is.

use std::rc::Rc;

use rune::{Curve, Easing, El, Icon, ScrollSpec, Transition, Vec2, col, el, icon, memo, row, text};

use ez_protocol::ApprovalReply;

use crate::answer;
use crate::icons;
use crate::look::{BODY, Look, SMALL, TITLE};
use crate::parts::{accent_button, body, quiet_button, raised_button};
use crate::plan_card::plan;
use crate::session::{Ask, Block, Part, Sign};
use crate::steps::{changed, steps};
use crate::tale::Tale;
use crate::trouble::{again, trouble};
use crate::window::Window;
use crate::words;

/// The width of the column.
pub const COLUMN: f32 = 720.0;
/// How long a message takes to rise, in seconds.
pub const RISE: f32 = 0.42;
/// How things spring: a little too far, and back.
pub const SPRING: Easing = Easing::Piecewise(&[
    [0.0, 0.0],
    [0.08, 0.22],
    [0.18, 0.58],
    [0.28, 0.86],
    [0.38, 1.0],
    [0.47, 1.035],
    [0.56, 1.03],
    [0.7, 1.008],
    [0.82, 0.998],
    [1.0, 1.0],
]);
/// The space between two parts.
const BETWEEN: f32 = 24.0;
/// A guess at the height of a part, until it is built.
const GUESS: f32 = 120.0;

/// The conversation in its scrolling frame. Each block of an answer is a row of its own, however long the answer is.
pub fn flow(window: &Window, look: &Look) -> El {
    let look = *look;
    let rows: Rc<[Place]> = places(&window.tale).into();
    let (named, built, guessed) = (Rc::clone(&rows), Rc::clone(&rows), Rc::clone(&rows));
    let column = col()
        .key("talk")
        .role("log")
        .label("Conversation")
        .w_full()
        .max_w(COLUMN)
        .virtual_rows(
            rows.len(),
            GUESS,
            move |window: &Window, at| {
                let place = named.get(at).copied().unwrap_or_default();
                match window.tale.talk.name(place.part) {
                    Some(name) if place.block == 0 => format!("part-{name}").into(),
                    Some(name) => format!("part-{name}-{}", place.block).into(),
                    None => "waits".into(),
                }
            },
            move |window: &Window, at| {
                let place = built.get(at).copied().unwrap_or_default();
                let below = if at + 1 == built.len() {
                    0.0
                } else {
                    below(place, &window.tale)
                };
                let one = one(place, window, &look);
                col().w_full().pb(below).transition(Transition::none()).child(one)
            },
        )
        .virtual_row_estimates(move |window: &Window, at| {
            let place = guessed.get(at).copied()?;
            let block = block_at(place, &window.tale)?;
            Some(answer::guess(block) + below(place, &window.tale))
        });
    let middle = col().w_full().px(24.0).pt(24.0).pb(16.0).items_center().child(column);
    col()
        .key(window.flow())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .child(middle)
}

/// What a row of the conversation shows: a part, or one block of an answer.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    part: usize,
    block: usize,
}

fn places(tale: &Tale) -> Vec<Place> {
    let waits = waits(tale).then_some(Place {
        part: tale.talk.len(),
        block: 0,
    });
    let parts = tale.talk.iter().enumerate().flat_map(|(part, one)| {
        let count = if let Part::Answer(blocks) = one {
            blocks.len().max(1)
        } else {
            1
        };
        (0..count).map(move |block| Place { part, block })
    });
    parts.chain(waits).collect()
}

fn block_at(place: Place, tale: &Tale) -> Option<&Block> {
    let Part::Answer(blocks) = tale.talk.get(place.part)? else {
        return None;
    };
    blocks.get(place.block)
}

/// The space under a row that is not the last one.
fn below(place: Place, tale: &Tale) -> f32 {
    let next = Place {
        block: place.block + 1,
        ..place
    };
    match (block_at(place, tale), block_at(next, tale)) {
        (Some(block), Some(next)) => answer::space(block, next),
        _ => BETWEEN,
    }
}

fn one(place: Place, window: &Window, look: &Look) -> El {
    let tale = &window.tale;
    match (tale.talk.get(place.part), &tale.ask, &tale.again) {
        (Some(Part::Answer(blocks)), ..) => blocks.get(place.block).map_or_else(el, |block| {
            let name = tale.talk.name(place.part).unwrap_or_default();
            let name = format!("block-{name}-{}", place.block);
            memo(name, (block, window.style), || answer::block(block, look))
        }),
        (Some(one), ..) => part(place.part, one, window, look),
        (None, Some(question), _) => ask(question, look),
        (None, None, Some(wait)) => again(wait, window, look),
        (None, None, None) => el(),
    }
}

/// Whether the session waits for something, which stands under all that was said.
const fn waits(tale: &Tale) -> bool {
    tale.ask.is_some() || tale.again.is_some()
}

fn part(at: usize, part: &Part, window: &Window, look: &Look) -> El {
    match part {
        Part::You { words, note, .. } => yours(words, *note, window.is_fresh(at), look),
        Part::Answer(_) => el(),
        Part::Steps { .. } => steps(at, part, window, look),
        Part::Files(files) => changed(files, window, look),
        Part::Note(sign, words) => note(*sign, words, look),
        Part::Plan(planned) => plan(planned, window, look),
        Part::Building { mode, .. } => note(Some(Sign::Mode), &format!("Goes on in {}", words::mode(*mode).0), look),
        Part::Trouble(what) => trouble(what, window, look),
    }
}

/// A line at the place where something happened to the session.
pub fn note(sign: Option<Sign>, words: &str, look: &Look) -> El {
    let line = row().w_full().min_h(28.0).gap(8.0).center_y();
    let line = match sign {
        Some(sign) => line.child(icon(picture(sign), 14.0).color(look.mut_)),
        None => line,
    };
    line.child(body(words.to_owned(), look.mut_).wrap().max_w_frac(0.8))
        .child(el().grow(1.0).h(1.0).fill(look.hair))
}

const fn picture(sign: Sign) -> &'static Icon {
    match sign {
        Sign::Model => &icons::LOOK,
        Sign::Back => &icons::BACK,
        Sign::Summary => &icons::NOTE,
        Sign::Stop => &icons::CLOSE,
        Sign::Mode => &icons::SHIELD,
    }
}

/// A question the session waits on.
fn ask(question: &Ask, look: &Look) -> El {
    let number = question.number;
    let answer = move |reply: ApprovalReply| move |window: &mut Window| window.answer(number, reply.clone());
    let buttons = row()
        .flex_wrap()
        .gap(8.0)
        .mt(16.0)
        .child(accent_button("allow-once", "Allow once", look).on_press(answer(ApprovalReply::AllowOnce)));
    let buttons = if question.always {
        let same = raised_button("allow-message", "Allow for this message", look);
        buttons.child(same.on_press(answer(ApprovalReply::AllowAlways)))
    } else {
        buttons
    };
    let refuse = quiet_button("refuse", "Don\u{2019}t allow", look);
    let buttons = buttons.child(refuse.on_press(answer(ApprovalReply::Deny)));
    let [near, far] = look.floats();
    let card = col()
        .key("ask")
        .role("group")
        .label(question.title.clone())
        .w_full()
        .padding(16.0)
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(far)
        .box_shadow(near)
        .box_shadow(look.ring())
        .child(text(question.title.clone()).font(TITLE).color(look.ink).wrap_anywhere());
    let card = if question.detail.is_empty() {
        card
    } else {
        card.child(
            body(question.detail.clone(), look.mut_)
                .wrap_anywhere()
                .selectable(true),
        )
    };
    card.child(buttons)
}

/// Your message. When it was just sent, it rises from the prompt box.
fn yours(words: &str, note: Option<&'static str>, fresh: bool, look: &Look) -> El {
    let said = text(words.to_owned())
        .font(BODY)
        .color(look.ink)
        .wrap()
        .selectable(true);
    let sheet = col()
        .self_end()
        .max_w_frac(0.8)
        .px(12.0)
        .py(8.0)
        .radius(look.corner(12.0))
        .fill(look.fill)
        .child(said);
    let sheet = if fresh {
        let from = Transition::scale_anchor(0.94, Vec2::new(1.0, 1.0)).combined(Transition::offset(0.0, 24.0));
        sheet
            .transition(from)
            .transition_motion(Curve::tween(RISE, SPRING), Curve::tween(RISE, SPRING))
    } else {
        sheet.transition(Transition::none())
    };
    let all = col().w_full().gap(4.0).child(sheet);
    match note {
        Some(note) => all.child(text(note).font(SMALL).color(look.mut_).self_end()),
        None => all,
    }
}
