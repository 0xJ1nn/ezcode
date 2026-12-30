//! What was done in a turn, step by step, and the files it changed.

use rune::{Color, El, Icon, col, el, icon, row, text};

use crate::look::{BODY, Look, MEDIUM, NUMBER, SMALL};
use crate::panel::View;
use crate::parts::{ICON, body, button, lines};
use crate::session::{Changed, Kind, Outcome, Part, Role, Standing, Step};
use crate::shine::Shine;
use crate::times::{running, span};
use crate::window::Window;
use crate::{icons, sidebar};

/// The width of the bar that shows how much of the change a file is.
const BAR: f32 = 36.0;

/// What was done, under one line that opens and closes.
pub fn steps(at: usize, part: &Part, window: &Window, look: &Look) -> El {
    let Part::Steps {
        took,
        since,
        steps,
        open,
    } = part
    else {
        return el();
    };
    let open = *open;
    let head = match (took, since) {
        (Some(took), _) if took.is_empty() && steps.len() == 1 => "1 step".to_owned(),
        (Some(took), _) if took.is_empty() => format!("{} steps", steps.len()),
        (Some(took), _) => format!("Worked for {took}"),
        (None, Some(since)) if window.seconds - since >= 5 => format!("Working for {}", span(window.seconds - since)),
        (None, _) => "Just started".to_owned(),
    };
    let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
    let line = row()
        .key(format!("steps-{}", window.tale.talk.name(at).unwrap_or_default()))
        .role("button")
        .label(head.clone())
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

/// The sign of a step, and who did it when that was a crew member.
const fn sign(kind: Kind) -> (&'static Icon, Option<&'static str>) {
    match kind {
        Kind::Crew(Role::Scout) => (&icons::FIND, Some("Scout")),
        Kind::Crew(Role::Builder) => (&icons::EDIT, Some("Builder")),
        Kind::Crew(Role::Tester) => (&icons::FLASK, Some("Tester")),
        Kind::Crew(Role::Reviewer) => (&icons::EYE, Some("Reviewer")),
        Kind::Read => (&icons::EYE, None),
        Kind::Search => (&icons::FIND, None),
        Kind::Change => (&icons::EDIT, None),
        Kind::Command => (&icons::TERM, None),
        Kind::Web => (&icons::GLOBE, None),
        Kind::Plan => (&icons::LIST, None),
        Kind::Other => (&icons::PLUG, None),
    }
}

fn step(step: &Step, window: &Window, look: &Look) -> El {
    let (what, name) = sign(step.kind);
    let runs = matches!(step.outcome, Outcome::Running(_));
    let first = if runs {
        sidebar::mark(Standing::Working, window.tick, look)
    } else {
        icon(what, ICON).color(look.mut_)
    };
    let end = match &step.outcome {
        Outcome::Plain | Outcome::Running(_) => el(),
        Outcome::Lines(added, removed) => lines(*added, *removed, 8.0, look),
        Outcome::Failed { what, .. } => body(what.clone(), look.del),
    };
    let more = text(step.more.clone())
        .font(rune::TextStyle {
            line_height: 20.0,
            ..SMALL
        })
        .color(look.mut_)
        .truncate();
    let took = match step.outcome {
        Outcome::Running(Some(since)) => running(window.seconds - since),
        _ => step.took.clone(),
    };
    let line = row()
        .role("listitem")
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .center_y()
        .child(row().size(16.0, 16.0).center().child(first));
    // A crew member is named with what it does. Without one, the tool is named with what it was used on.
    let now = window.moment().filter(|_| runs);
    let (first, words) = match name {
        Some(name) => (name, row().gap(8.0).child(doing(&step.what, now, look)).child(more)),
        None => (step.what.as_str(), row().child(doing(&step.more, now, look).truncate())),
    };
    let line = line
        .child(body(first.to_owned(), look.mut_).min_w(64.0))
        .child(words.grow(1.0).min_w(0.0))
        .child(end);
    let Outcome::Failed { why, .. } = &step.outcome else {
        return line.child(text(took).font(NUMBER).color(look.mut_).w(48.0).align(rune::Align::End));
    };
    if why.is_empty() {
        return line;
    }
    // It begins where the words above it do.
    let why = body(why.clone(), look.mut_).wrap_anywhere().selectable(true);
    col()
        .w_full()
        .child(line)
        .child(col().w_full().pl(96.0).mt(4.0).pb(8.0).child(why))
}

/// What a step does. With a moment, because it runs, a light passes over it.
fn doing(words: &str, now: Option<f64>, look: &Look) -> El {
    let shine = Shine {
        ink: look.mut_,
        light: look.ink,
        half: 0.12,
        every: 2.6,
    };
    match now {
        Some(now) => shine.over(words, BODY, now),
        None => body(words.to_owned(), look.ink),
    }
}

/// The files that changed. While the panel shows each of them, only their number stands here.
pub fn changed(files: &[Changed], window: &Window, look: &Look) -> El {
    let (added, removed) = files
        .iter()
        .fold((0, 0), |(a, r), file| (a + file.added, r + file.removed));
    let count = if files.len() == 1 {
        "1 file changed".to_owned()
    } else {
        format!("{} files changed", files.len())
    };
    let name = text(count).font(MEDIUM).color(look.ink);
    let head = row()
        .h(44.0)
        .pl(12.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .child(name)
        .child(lines(added, removed, 8.0, look));
    let review = button("review", "Review", look);
    let review = review.on_press(|window: &mut Window| window.turn_panel_to(View::Changes));
    let head = head.child(el().grow(1.0)).child(review);
    let card = col()
        .w_full()
        .radius(look.corner(12.0))
        .fill(look.bg)
        .border(1.0, look.hair)
        .child(head);
    if window.shows_panel() {
        return card;
    }
    card.child(file_lines(files, look).px(4.0).pb(4.0))
}

/// Every file, with how much of the change it is.
pub fn file_lines(files: &[Changed], look: &Look) -> El {
    let size = |file: &Changed| file.added + file.removed;
    let most = files.iter().map(size).max().unwrap_or(1).max(1);
    files
        .iter()
        .fold(col().w_full(), |all, file| all.child(file_line(file, most, look)))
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
    let path = file.path.clone();
    row()
        .key(format!("file-{}", file.path))
        .label(format!(
            "{}, {} lines added, {} removed",
            file.path, file.added, file.removed
        ))
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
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
        .role("button")
        .focusable(true)
        .hover_fill(look.fill)
        .on_press(move |window: &mut Window| window.open_file(path.clone()))
}
