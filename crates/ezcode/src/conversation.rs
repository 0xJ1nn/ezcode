//! The conversation: one column with one left edge. Only the parts in view are built, however long it is.

use rune::{Color, Curve, Easing, El, Icon, ScrollSpec, Transition, Vec2, col, el, icon, row, text};

use crate::look::{ANSWER, BODY, Look, MEDIUM, NUMBER, SMALL};
use crate::parts::{ICON, body, button, lines, runs};
use crate::session::{Block, Changed, Outcome, Part, Role, Standing, Step};
use crate::shine::Shine;
use crate::window::Window;
use crate::{icons, sidebar};

/// The width of the column.
pub const COLUMN: f32 = 720.0;
/// How long a message takes to rise, in seconds.
pub const RISE: f32 = 0.42;
/// How it rises: a little too far, and back.
const SPRING: Easing = Easing::Piecewise(&[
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
/// The width of the bar that shows how much of the change a file is.
const BAR: f32 = 36.0;
/// A guess at the height of a part, until it is built.
const GUESS: f32 = 120.0;

/// The conversation in its scrolling frame.
pub fn flow(window: &Window, look: &Look) -> El {
    let look = *look;
    let column = col()
        .key("talk")
        .role("log")
        .label("Conversation")
        .w_full()
        .max_w(COLUMN)
        .virtual_rows(
            window.talk.len(),
            GUESS,
            |_: &Window, at| format!("part-{at}").into(),
            move |window: &Window, at| {
                let below = if at + 1 == window.talk.len() { 0.0 } else { BETWEEN };
                let Some(one) = window.talk.get(at) else { return el() };
                col()
                    .w_full()
                    .pb(below)
                    .transition(Transition::none())
                    .child(part(at, one, window, &look))
            },
        );
    let middle = col().w_full().px(24.0).pt(24.0).pb(16.0).items_center().child(column);
    col()
        .key("flow")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .child(middle)
}

fn part(at: usize, part: &Part, window: &Window, look: &Look) -> El {
    match part {
        Part::You { words, note } => yours(words, *note, window.is_fresh(at), look),
        Part::Answer(blocks) => blocks.iter().fold(col().max_w(ANSWER_WIDTH).gap(8.0), |all, block| {
            all.child(answer(block, look))
        }),
        Part::Steps { head, steps, open } => steps_of(at, head, steps, *open, window, look),
        Part::Files(files) => changed(files, look),
    }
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
        .radius(12.0)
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

/// Sixty-eight figures of the text font: the longest line that reads well.
const ANSWER_WIDTH: f32 = 523.6;

fn answer(block: &Block, look: &Look) -> El {
    match block {
        Block::Text(words) => runs(words, ANSWER, look),
        Block::List(items) => items.iter().fold(col().role("list").gap(4.0), |all, item| {
            let dot = el().absolute(2.0, 9.0).size(4.0, 4.0).radius(2.0).fill(look.mut_);
            all.child(
                col()
                    .role("listitem")
                    .pl(16.0)
                    .child(dot)
                    .child(runs(item, ANSWER, look)),
            )
        }),
    }
}

fn steps_of(at: usize, head: &str, steps: &[Step], open: bool, window: &Window, look: &Look) -> El {
    let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
    let line = row()
        .key(format!("steps-{at}"))
        .role("button")
        .label(head.to_owned())
        .expanded(open)
        .focusable(true)
        .hover_group()
        .h(24.0)
        .gap(4.0)
        .center_y()
        .self_start()
        .child(body(head, look.mut_).group_color(look.ink))
        .child(icon(&icons::DOWN, ICON).color(look.mut_).icon_rotation(turn))
        .on_press(move |window: &mut Window| window.open_or_close(at));
    if !open {
        return line;
    }
    let all = steps.iter().fold(col().role("list").w_full().pt(4.0), |all, one| {
        all.child(step(one, window, look))
    });
    col().w_full().child(line).child(all)
}

const fn sign(role: Role) -> (&'static Icon, &'static str) {
    match role {
        Role::Scout => (&icons::FIND, "Scout"),
        Role::Builder => (&icons::EDIT, "Builder"),
        Role::Tester => (&icons::FLASK, "Tester"),
        Role::Reviewer => (&icons::EYE, "Reviewer"),
    }
}

fn step(step: &Step, window: &Window, look: &Look) -> El {
    let (what, name) = sign(step.role);
    let runs = step.outcome == Outcome::Running;
    let first = if runs {
        sidebar::mark(Standing::Working, window.tick, look)
    } else {
        icon(what, ICON).color(look.mut_)
    };
    let end = match &step.outcome {
        Outcome::Plain | Outcome::Running => el(),
        Outcome::Lines(added, removed) => lines(*added, *removed, 8.0, look),
        Outcome::Failed(why) => body(why.clone(), look.del),
    };
    let more = text(step.more.clone())
        .font(rune::TextStyle {
            line_height: 20.0,
            ..SMALL
        })
        .color(look.mut_)
        .truncate();
    row()
        .role("listitem")
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .center_y()
        .child(row().size(16.0, 16.0).center().child(first))
        .child(body(name, look.mut_).w(64.0))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .child(doing(step, window.moment(), look))
                .child(more),
        )
        .child(end)
        .child(
            text(step.took.clone())
                .font(NUMBER)
                .color(look.mut_)
                .w(48.0)
                .align(rune::Align::End),
        )
}

/// What a step does. While it runs, a light passes over it.
fn doing(step: &Step, now: Option<f64>, look: &Look) -> El {
    let shine = Shine {
        ink: look.mut_,
        light: look.ink,
        half: 0.12,
        every: 2.6,
    };
    match now {
        Some(now) if step.outcome == Outcome::Running => shine.over(&step.what, BODY, now),
        _ => body(step.what.clone(), look.ink),
    }
}

fn changed(files: &[Changed], look: &Look) -> El {
    let (added, removed) = files
        .iter()
        .fold((0, 0), |(a, r), file| (a + file.added, r + file.removed));
    let most = files
        .iter()
        .map(|file| file.added + file.removed)
        .max()
        .unwrap_or(1)
        .max(1);
    let name = text(format!("{} files changed", files.len()))
        .font(MEDIUM)
        .color(look.ink);
    let head = row()
        .h(44.0)
        .pl(12.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .child(name)
        .child(lines(added, removed, 8.0, look));
    let head = head
        .child(el().grow(1.0))
        .child(button("review", "Review", look).on_press(crate::parts::later));
    let rows = files.iter().fold(col().w_full().px(4.0).pb(4.0), |all, file| {
        all.child(file_line(file, most, look))
    });
    col()
        .w_full()
        .radius(12.0)
        .fill(look.bg)
        .border(1.0, look.hair)
        .child(head)
        .child(rows)
}

fn file_line(file: &Changed, most: u32, look: &Look) -> El {
    let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
    let folder = if name.chars().count() > 18 { "" } else { folder };
    let wide = |lines: u32| (lines as f32 / most as f32 * BAR).max(3.0);
    let part = |wide: f32, color: Color| el().h(4.0).w(wide).radius(2.0).fill(color);
    let bar = row().w(BAR).h(4.0).gap(2.0);
    let bar = if file.removed == 0 {
        bar.child(part(wide(file.added), look.add))
    } else {
        let removed = wide(file.removed);
        bar.child(part(wide(file.added).min(BAR - 2.0 - removed), look.add))
            .child(part(removed, look.del))
    };
    row()
        .key(format!("file-{}", file.path))
        .role("button")
        .label(format!(
            "{}, {} lines added, {} removed",
            file.path, file.added, file.removed
        ))
        .focusable(true)
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover_fill(look.fill)
        .child(icon(&icons::FILE, ICON).color(look.mut_))
        .child(body(name, look.ink).truncate())
        .child(
            text(folder.to_owned())
                .font(SMALL)
                .color(look.mut_)
                .truncate()
                .grow(1.0),
        )
        .child(bar)
        .child(lines(file.added, file.removed, 4.0, look).min_w(60.0).justify_end())
        .on_press(crate::parts::later)
}
