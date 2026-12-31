//! What the cards say. A half card holds one answer, a larger one adds detail to it.

use rune::{El, TextStyle, Tx, col, el, icon, row, text, text_input};

use ez_client::reading::{TodoItem, TodoStatus};

use crate::board::{Size, Widget};
use crate::commits::commits;
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, SMALL_NUMBER, blend, head};
use crate::parts::{body, lines_in};
use crate::pictures::{arc, at_work, mirror, open, pieces};
use crate::session::{Changed, Kind, Outcome, Part, Role, Step};
use crate::spend::spend;
use crate::steps::file_lines;
use crate::times::running;
use crate::window::Window;

/// The answer of a card.
const ANSWER: TextStyle = number(32.0, 32.0, -0.96);
/// The answer inside the arc.
const IN_ARC: TextStyle = number(28.0, 30.0, -0.84);
/// The clock of the card that says what happens now.
const CLOCK: TextStyle = number(24.0, 28.0, -0.48);

const fn number(size: f32, line: f32, tracking: f32) -> TextStyle {
    TextStyle {
        features: "'tnum' 1",
        ..head(size, 500.0, line, tracking)
    }
}

/// What stands inside a card that leaves it `wide` points.
pub fn inside(widget: Widget, size: Size, wide: f32, window: &Window, look: &Look) -> El {
    match (widget, size) {
        (Widget::Now, _) => now(window, look),
        (Widget::Changes, Size::Full) => every_file(window, look),
        (Widget::Changes, _) => files(window, look),
        (Widget::ToDo, Size::Full) => every_task(window, look),
        (Widget::ToDo, _) => tasks(window, look),
        (Widget::Context, _) => context(window, look),
        (Widget::Spend, _) => spend(window, look),
        (Widget::Commits, _) => commits(size, wide, window, look),
        (Widget::Note, _) => note(window, look),
    }
}

/// The short fact in the title of a card that is not a half one.
pub fn aside(widget: Widget, window: &Window, look: &Look) -> Option<El> {
    match widget {
        Widget::Changes => {
            let files = window.changed();
            let (added, removed) = sum(files);
            (!files.is_empty()).then(|| lines_in(SMALL_NUMBER, added, removed, 8.0, look))
        }
        Widget::ToDo => {
            let todo = &window.tale.facts.todo;
            let said = format!("{} of {}", done(todo), todo.len());
            (!todo.is_empty()).then(|| text(said).font(SMALL).color(look.mut_))
        }
        Widget::Now | Widget::Context | Widget::Spend | Widget::Commits | Widget::Note => None,
    }
}

/// An answer, and what it counts.
pub fn answer(number: String, unit: &str, look: &Look) -> El {
    row()
        .h(32.0)
        .gap(6.0)
        .items_baseline()
        .child(text(number).font(ANSWER).color(look.ink))
        .child(body(unit.to_owned(), look.mut_).truncate())
}

/// One line at the foot of a card.
pub fn foot(said: El) -> El {
    col().w_full().grow(1.0).justify_end().pt(8.0).child(row().child(said))
}

/// A small line of text, cut where it runs out of room.
pub fn small(words: impl Into<String>, look: &Look) -> El {
    text(words.into()).font(SMALL_NUMBER).color(look.mut_).truncate()
}

/// What a card says while there is nothing to show.
pub fn nothing(words: &str, look: &Look) -> El {
    body(words.to_owned(), look.mut_).wrap()
}

fn now(window: &Window, look: &Look) -> El {
    let (sign, name, what) = moment(window);
    let works = window.works();
    let face = row().size(40.0, 40.0).center().radius(look.corner(12.0));
    let face = if works {
        face.fill(blend(look.bg, look.acc, 0.14))
            .child(icon(sign, 20.0).color(look.acc))
    } else {
        face.fill(look.fill).child(icon(sign, 20.0).color(look.ink))
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(name).font(MEDIUM).color(look.ink))
        .child(body(what, look.mut_).truncate());
    let all = row().w_full().gap(12.0).center_y().child(face).child(words);
    match window.tale.since.filter(|_| works) {
        Some(since) => all.child(text(running(window.seconds - since)).font(CLOCK).color(look.ink)),
        None => all,
    }
}

/// Who is at it and with what.
fn moment(window: &Window) -> (&'static rune::Icon, &'static str, String) {
    let sign = &icons::WAND;
    if let Some(ask) = &window.tale.ask {
        return (sign, "Needs you", ask.title.clone());
    }
    let last = window.tale.talk.iter().rev().find_map(|part| match part {
        Part::Steps { steps, .. } => steps.last(),
        _ => None,
    });
    if !window.works() {
        return match last {
            Some(step) => (sign, "Done", said(step)),
            None if window.tale.is_new() => (sign, "Ready", "Waiting for your first message".to_owned()),
            None => (sign, "Done", "Answered".to_owned()),
        };
    }
    let Some(step) = last.filter(|step| matches!(step.outcome, Outcome::Running(_))) else {
        return (sign, "ez", "Thinking".to_owned());
    };
    let (sign, name) = match step.kind {
        Kind::Crew(Role::Scout) => (&icons::FIND, "Scout"),
        Kind::Crew(Role::Builder) => (&icons::EDIT, "Builder"),
        Kind::Crew(Role::Tester) => (&icons::FLASK, "Tester"),
        Kind::Crew(Role::Reviewer) => (&icons::EYE, "Reviewer"),
        Kind::Read | Kind::Search | Kind::Change | Kind::Command | Kind::Web | Kind::Plan | Kind::Other => (sign, "ez"),
    };
    (sign, name, said(step))
}

fn said(step: &Step) -> String {
    match step.kind {
        Kind::Crew(_) => step.what.clone(),
        Kind::Read | Kind::Search | Kind::Change | Kind::Command | Kind::Web | Kind::Plan | Kind::Other => {
            format!("{} {}", step.what, step.more).trim_end().to_owned()
        }
    }
}

fn sum(files: &[Changed]) -> (u32, u32) {
    let add = |(added, removed), file: &Changed| (added + file.added, removed + file.removed);
    files.iter().fold((0, 0), add)
}

fn files(window: &Window, look: &Look) -> El {
    let files = window.changed();
    let unit = if files.len() == 1 { "file" } else { "files" };
    let all = col()
        .w_full()
        .grow(1.0)
        .child(answer(files.len().to_string(), unit, look));
    if files.is_empty() {
        return all.child(foot(small("Nothing yet", look)));
    }
    let (added, removed) = sum(files);
    let picture = mirror(files, look)
        .mt(8.0)
        .label(format!("{added} lines added, {removed} removed"));
    all.child(picture)
        .child(foot(lines_in(SMALL_NUMBER, added, removed, 6.0, look)))
}

fn every_file(window: &Window, look: &Look) -> El {
    match window.changed() {
        [] => nothing("Nothing has changed yet.", look),
        files => col().mx(-8.0).child(file_lines(files, look)),
    }
}

fn done(todo: &[TodoItem]) -> usize {
    todo.iter().filter(|item| item.status == TodoStatus::Done).count()
}

/// The task that is worked on, while the session works.
fn at(window: &Window) -> Option<usize> {
    let doing = |item: &TodoItem| item.status == TodoStatus::InProgress;
    let place = window.tale.facts.todo.iter().position(doing);
    place.filter(|_| window.works())
}

fn tasks(window: &Window, look: &Look) -> El {
    let todo = &window.tale.facts.todo;
    if todo.is_empty() {
        return nothing("Nothing planned yet.", look);
    }
    let count = done(todo);
    let which: Vec<bool> = todo.iter().map(|item| item.status == TodoStatus::Done).collect();
    let picture = pieces(&which, at(window), look)
        .role("img")
        .label(format!("{count} of {} done", todo.len()));
    let next = todo.iter().find(|item| item.status != TodoStatus::Done);
    let next = next.map_or("All done", |item| item.text.as_str());
    col()
        .w_full()
        .grow(1.0)
        .child(answer(count.to_string(), &format!("of {} done", todo.len()), look))
        .child(picture.mt(16.0))
        .child(foot(small(next, look)))
}

fn every_task(window: &Window, look: &Look) -> El {
    let todo = &window.tale.facts.todo;
    if todo.is_empty() {
        return nothing("ez writes its plan here once it starts.", look);
    }
    let at = at(window);
    let rows = todo.iter().enumerate().map(|(place, item)| {
        let is_done = item.status == TodoStatus::Done;
        let square = row().size(16.0, 16.0).center().radius(4.0);
        let square = if is_done {
            square.fill(look.ink).child(icon(&icons::CHECK, 12.0).color(look.bg))
        } else if at == Some(place) {
            at_work(square.fill(look.bg), 10.0, look)
        } else {
            open(square, look)
        };
        let ink = if is_done { look.mut_ } else { look.ink };
        let state = match item.status {
            TodoStatus::Done => "done",
            TodoStatus::InProgress => "being worked on",
            TodoStatus::Pending => "open",
        };
        row()
            .role("listitem")
            .label(format!("{}, {state}", item.text))
            .w_full()
            .min_h(28.0)
            .gap(8.0)
            .center_y()
            .child(square)
            .child(body(item.text.clone(), ink).truncate())
    });
    rows.fold(col().role("list").w_full(), El::child)
}

/// Tokens in thousands, as the design writes them.
fn thousands(tokens: u64) -> String {
    if tokens == 0 {
        return "0".to_owned();
    }
    format!("{}k", tokens.div_ceil(1000))
}

fn note(window: &Window, look: &Look) -> El {
    text_input(&window.note, BODY)
        .key("note")
        .label("Note")
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .placeholder(Widget::Note.about(), look.mut_)
        .w_full()
        .grow(1.0)
        .min_h(64.0)
        .on_edit(|window: &mut Window| &mut window.note)
        .on_input_change(|window: &mut Window, tx: &mut Tx| window.keep_note(tx))
}

fn context(window: &Window, look: &Look) -> El {
    let held = window.tale.facts.held;
    let Some(room) = window.room else {
        return answer(thousands(held), "tokens", look);
    };
    let share = (held as f32 / room as f32).min(1.0);
    let percent = format!("{}%", (share * 100.0).round());
    let inside = row()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(30.0)
        .justify_center()
        .child(text(percent.clone()).font(IN_ARC).color(look.ink));
    let picture = el()
        .self_center()
        .size(120.0, 62.0)
        .role("img")
        .label(format!("{percent} full"))
        .child(arc(share, look))
        .child(inside);
    let words = format!("{} of {} tokens", thousands(held), thousands(room));
    let below = col().w_full().grow(1.0).justify_end().items_center().pt(4.0);
    col()
        .w_full()
        .grow(1.0)
        .child(picture)
        .child(below.child(small(words, look)))
}
