//! The plan of a session in Plan mode: a route with a stop for each step, to build, to change, or to put away.

use ez_client::reading::{TodoItem, TodoStatus};
use ez_protocol::{PermissionMode, Plan, PlanState};
use rune::text::TextWrap;
use rune::{Color, El, Icon, TextEdit, Tx, col, el, icon, row, text, text_input};

use crate::conversation::{COLUMN, note};
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, SMALL_MEDIUM, TITLE, below, blend};
use crate::parts::{accent_button, body, icon_button, quiet_button, raised_button, runs};
use crate::pictures::{pieces, washed};
use crate::session::{Block, Planned, Sign};
use crate::tale::plan_mode::Edit;
use crate::window::Window;
use crate::words::blocks;

/// The height of a step, of one that is being changed, and of the check at the end.
const STEP: f32 = 52.0;
const CHANGED: f32 = 40.0;
const END: f32 = 28.0;
/// The side of a stop.
const STOP: f32 = 24.0;

/// A plan, by what became of it.
pub fn plan(planned: &Planned, window: &Window, look: &Look) -> El {
    match &planned.state {
        PlanState::Open => open(planned, window, look),
        PlanState::PutAway => put_away(planned, look),
        PlanState::Accepted { .. } => accepted(planned, look),
    }
}

/// The plan that waits for the user.
fn open(planned: &Planned, window: &Window, look: &Look) -> El {
    let edit = window.tale.edit.as_ref().filter(|edit| edit.id == planned.id);
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text("Plan").font(TITLE).color(look.ink).role("heading").grow(1.0))
        .child(text("Nothing has been changed yet").font(SMALL).color(look.mut_));
    let head = if edit.is_some() {
        head
    } else {
        let away = icon_button("put-away", &icons::CLOSE, "Put the plan away (esc)", look.mut_, look);
        head.child(away.mt(-4.0).mr(-8.0).mb(-4.0).on_press(|window: &mut Window| {
            window.leave_plan();
        }))
    };
    let (steps, buttons) = match edit {
        Some(edit) => (changing(edit, &planned.plan, look), save(edit, look)),
        None => (route(&planned.plan, look), choose(look)),
    };
    let [near, far] = look.floats();
    let card = col()
        .key("plan")
        .role("group")
        .label("Plan")
        .w_full()
        .padding(16.0)
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(far)
        .box_shadow(near)
        .box_shadow(look.ring());
    let rows = planned.plan.steps.len() as f32;
    washed(card, [COLUMN, 156.0 + rows * STEP], look)
        .child(head)
        .child(
            body(planned.plan.say.clone(), look.ink)
                .wrap_anywhere()
                .text_wrap(TextWrap::Pretty)
                .selectable(true)
                .mt(4.0),
        )
        .child(steps.mt(16.0))
        .child(buttons.mt(16.0))
}

/// What can be done with a plan.
fn choose(look: &Look) -> El {
    let build = |mode| move |window: &mut Window, tx: &mut Tx| window.build_plan(mode, tx);
    row()
        .flex_wrap()
        .gap(8.0)
        .child(accent_button("build", "Build it", look).on_press(build(PermissionMode::Build)))
        .child(raised_button("build-auto", "Build on Auto", look).on_press(build(PermissionMode::Auto)))
        .child(quiet_button("edit-plan", "Edit", look).on_press(|window: &mut Window| window.tale.edit_plan()))
}

fn save(edit: &Edit, look: &Look) -> El {
    let save = accent_button("save-plan", "Save", look);
    let save = if edit.steps().is_empty() {
        save.disabled(true).opacity(0.4)
    } else {
        save.on_press(|window: &mut Window| window.save_plan())
    };
    let cancel = quiet_button("cancel-plan", "Cancel", look);
    row()
        .gap(8.0)
        .child(save)
        .child(cancel.on_press(|window: &mut Window| window.tale.edit = None))
}

/// The steps, one stop each, and the check at the end.
fn route(plan: &Plan, look: &Look) -> El {
    let steps = plan.steps.iter().enumerate().map(|(place, step)| {
        let words = body(step.text.clone(), look.ink).wrap_anywhere().selectable(true);
        let words = col().grow(1.0).min_w(0.0).pt(2.0).child(words);
        let words = match &step.file {
            Some(file) => words.child(
                row()
                    .gap(4.0)
                    .mt(2.0)
                    .center_y()
                    .child(icon(&icons::FILE, 12.0).color(look.mut_))
                    .child(text(file.clone()).font(SMALL).color(look.mut_).truncate()),
            ),
            None => words,
        };
        stop(number(place, look), STEP, look).child(words)
    });
    col().role("list").w_full().children(steps).child(end(plan, look))
}

/// The same while every step is a line of text.
fn changing(edit: &Edit, plan: &Plan, look: &Look) -> El {
    let steps = edit.steps.iter().enumerate().map(|(place, (words, _))| {
        let field = field(words, format!("step-{place}"), format!("Step {}", place + 1), look)
            .on_edit_opt(move |window: &mut Window| Some(&mut window.tale.edit.as_mut()?.steps.get_mut(place)?.0));
        let away = icon_button("remove", &icons::CLOSE, "Remove this step", look.mut_, look)
            .key(format!("remove-{place}"))
            .mt(-2.0)
            .on_press(move |window: &mut Window| {
                if let Some(edit) = &mut window.tale.edit {
                    edit.steps.remove(place);
                }
            });
        stop(number(place, look), CHANGED, look)
            .child(bed(field, look))
            .child(away)
    });
    let new = field(&edit.new, "step-new".to_owned(), "Add a step".to_owned(), look)
        .placeholder("Add a step\u{2026}", look.mut_)
        .on_edit_opt(|window: &mut Window| window.tale.edit.as_mut().map(|edit| &mut edit.new))
        .on_submit(|window: &mut Window, _: &mut Tx| {
            if let Some(edit) = &mut window.tale.edit {
                edit.add();
            }
        });
    let plus = sign(look.fill2).child(icon(&icons::PLUS, 12.0).color(look.ink));
    let new = stop(plus, CHANGED, look).child(bed(new, look)).child(el());
    col()
        .role("list")
        .w_full()
        .children(steps)
        .child(new)
        .child(end(plan, look))
}

fn field(words: &TextEdit, key: String, name: String, look: &Look) -> El {
    text_input(words, BODY)
        .key(key)
        .label(name)
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .grow(1.0)
        .min_w(0.0)
        .on_key_preview(|window: &mut Window, key, _: &mut Tx| window.stop_on(key))
}

fn bed(field: El, look: &Look) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .h(28.0)
        .px(8.0)
        .mt(-2.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(if look.dark { look.fill2 } else { look.fill })
        .child(field)
}

/// How it is checked that the work is right.
fn end(plan: &Plan, look: &Look) -> El {
    let flask = sign(blend(look.up, look.acc, 0.16)).child(icon(&icons::FLASK, 14.0).color(look.acc));
    let mut words = vec![crate::session::Run::Plain("Checked by ".to_owned())];
    match blocks(&plan.check).into_iter().next() {
        Some(Block::Text(check)) => words.extend(check),
        _ => words.push(crate::session::Run::Plain(plan.check.clone())),
    }
    row()
        .role("listitem")
        .w_full()
        .min_h(END)
        .gap(12.0)
        .items_start()
        .child(flask)
        .child(runs(&words, BODY, look).wrap().grow(1.0).min_w(0.0).pt(2.0))
}

/// A place on the route, with the way to the next one.
fn stop(sign: El, high: f32, look: &Look) -> El {
    let way = el()
        .pin(Some(11.0), Some(STOP + 4.0), None, Some(4.0))
        .w(2.0)
        .radius(1.0)
        .fill(blend(look.off, look.acc, 0.26));
    row()
        .role("listitem")
        .w_full()
        .min_h(high)
        .gap(12.0)
        .items_start()
        .child(way)
        .child(sign)
}

fn sign(fill: Color) -> El {
    row().size(STOP, STOP).center().radius(STOP / 2.0).fill(fill)
}

/// The number of a step. The first one is lit.
fn number(place: usize, look: &Look) -> El {
    let (fill, ink) = if place == 0 {
        (look.acc, look.on_acc)
    } else {
        (look.fill2, look.ink)
    };
    let sign = sign(fill).child(text((place + 1).to_string()).font(SMALL_MEDIUM).color(ink));
    if place == 0 {
        sign.box_shadow(below(0.0, 14.0, look.acc.alpha(0.4)))
    } else {
        sign
    }
}

/// The line that stands for a plan that was put away.
fn put_away(planned: &Planned, look: &Look) -> El {
    let id = planned.id.clone();
    note(Some(Sign::Summary), "Plan put away. Nothing was changed.", look)
        .child(quiet_button("show-plan", "Show", look).on_press(move |window: &mut Window| window.show_plan(&id)))
}

/// The plan that was accepted, folded to one line, and how far it is.
fn accepted(planned: &Planned, look: &Look) -> El {
    let steps = planned.plan.steps.len();
    let many = if steps == 1 { "" } else { "s" };
    let is_done = |item: &TodoItem| item.status == TodoStatus::Done;
    let done: Vec<bool> = planned.todo.iter().map(is_done).collect();
    let at = planned
        .todo
        .iter()
        .position(|item| item.status == TodoStatus::InProgress);
    let count = done.iter().filter(|done| **done).count();
    let said = format!("{count} of {} steps done", done.len());
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text("Plan accepted").font(MEDIUM).color(look.ink))
        .child(body(format!("{steps} step{many}, now in the to-do list"), look.mut_).wrap());
    let id = planned.id.clone();
    let show = quiet_button("whole-plan", if planned.whole { "Hide" } else { "Show" }, look)
        .expanded(planned.whole)
        .on_press(move |window: &mut Window| window.tale.fold_plan(&id));
    let head = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(tile(&icons::CHECK, look))
        .child(words)
        .child(show);
    let card = col()
        .role("group")
        .label("Plan accepted")
        .w_full()
        .padding(12.0)
        .radius(look.corner(12.0))
        .fill(look.bg)
        .border(1.0, look.hair);
    let card = washed(card, [COLUMN, 86.0], look)
        .child(head)
        .child(pieces(&done, at, look).mt(12.0).role("img").label(said));
    if planned.whole {
        card.child(route(&planned.plan, look).mt(16.0))
    } else {
        card
    }
}

fn tile(what: &'static Icon, look: &Look) -> El {
    row()
        .size(40.0, 40.0)
        .center()
        .radius(look.corner(12.0))
        .fill(blend(look.up, look.acc, 0.16))
        .child(icon(what, 20.0).color(look.acc))
}
