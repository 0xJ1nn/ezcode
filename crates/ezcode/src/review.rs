//! The view of the side panel in which you read what changed, one file at a time.

use rune::{El, ScrollSpec, TextStyle, Transition, col, icon, row, text};

use ez_protocol::SessionAction;

use crate::diff::{Diff, Fate, Line};
use crate::icons;
use crate::look::{CODE, Look, MEDIUM, SMALL, blend, lies};
use crate::panel::View;
use crate::parts::{ICON, body, button, later, lines};
use crate::session::{Changed, Part};
use crate::window::Window;

/// The space at the sides of the view.
const SIDE: f32 = 16.0;
/// The height of a line of code.
const LINE: f32 = 20.0;
/// The place of the number before a line, with the space after it.
const NUMBER: f32 = 48.0;
/// The width of a letter of the code, at its size here.
const LETTER: f32 = 7.2;

impl Window {
    /// Shows another view of the panel.
    pub(crate) fn turn_panel_to(&mut self, view: View) {
        self.view = view;
        self.panel = Some(true);
        self.look_up_view();
        if view == View::Widgets {
            self.request_widgets();
        }
    }

    /// Shows what changed in a file.
    pub(crate) fn open_file(&mut self, path: String) {
        self.file = Some(path);
        self.turn_panel_to(View::Changes);
    }

    /// Asks for what the view of the panel shows, unless it is there already.
    pub(crate) fn look_up_view(&self) {
        let wants: &[SessionAction] = match self.view {
            View::Widgets => &[SessionAction::ListCommits, SessionAction::ReadSpend],
            View::Changes => &[SessionAction::ListChanges],
            View::Files => &[SessionAction::ListFiles, SessionAction::ListChanges],
        };
        if let (Some(live), Some(id)) = (&self.live, &self.shown) {
            wants.iter().for_each(|what| live.tell(id, what.clone()));
        }
    }

    /// The files the session changed, the last one first.
    pub(crate) fn changed(&self) -> &[Changed] {
        let files = self.tale.talk.iter().rev().find_map(|part| match part {
            Part::Files(files) => Some(files.as_slice()),
            _ => None,
        });
        files.unwrap_or_default()
    }
}

/// The view, `wide` points wide.
pub fn review(window: &Window, wide: f32, look: &Look) -> El {
    let files = window.changed();
    let chosen = files.iter().find(|file| window.file.as_ref() == Some(&file.path));
    let page = col()
        .w_full()
        .grow(1.0)
        .pt(12.0)
        .pb(SIDE)
        .gap(12.0)
        .child(head(files, window.whole, look));
    let page = if files.is_empty() {
        page
    } else {
        page.child(names(files, chosen, look))
    };
    let all = window.tale.diffs.iter();
    let diff = chosen.and_then(|chosen| all.clone().position(|diff| diff.path == chosen.path));
    let page = match (chosen, diff) {
        (None, _) if files.is_empty() => page.child(empty("Nothing has changed yet.".to_owned(), look)),
        (None, _) => page.child(empty("Pick a file to see its diff.".to_owned(), look)),
        // It is on its way.
        (Some(_), None) => page,
        (Some(file), Some(at)) => page.child(match &window.tale.diffs[at] {
            Diff { lines: None, .. } => empty(format!("{} is not text.", name(&file.path)), look),
            Diff {
                lines: Some(lines),
                wide: letters,
                ..
            } => code(at, lines.len(), (NUMBER + letters * LETTER + SIDE).max(wide), look),
        }),
    };
    col()
        .key("review")
        .role("tabpanel")
        .label("Changes")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .scroll(ScrollSpec::default())
        .child(page)
}

fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn head(files: &[Changed], whole: bool, look: &Look) -> El {
    let sum = |of: fn(&Changed) -> u32| files.iter().map(of).sum();
    let unit = if files.len() == 1 { "file" } else { "files" };
    let count = text(format!("{} {unit}", files.len())).font(MEDIUM).color(look.ink);
    let all = row().w_full().h(28.0).px(SIDE).gap(8.0).center_y().child(count);
    let all = all.child(lines(sum(|file| file.added), sum(|file| file.removed), 8.0, look).grow(1.0));
    if whole {
        all.child(button("reviewed", "Mark as reviewed", look).on_press(later))
    } else {
        all
    }
}

/// The name of every file, in the order in which they changed.
fn names(files: &[Changed], chosen: Option<&Changed>, look: &Look) -> El {
    let all = row().role("tablist").label("Files").focus_group().gap(2.0);
    let all = files.iter().rev().fold(all, |all, file| {
        let is_chosen = chosen == Some(file);
        let twice = files.iter().filter(|one| name(&one.path) == name(&file.path)).count() > 1;
        let words = if twice { &file.path } else { name(&file.path) };
        let path = file.path.clone();
        let one = row()
            .key(format!("read-{path}"))
            .role("tab")
            .label(path.clone())
            .a11y_selected(is_chosen)
            .focusable(true)
            .h(28.0)
            .px(8.0)
            .center_y()
            .radius(look.corner(8.0))
            .child(body(words.to_owned(), if is_chosen { look.ink } else { look.mut_ }))
            .on_press(move |window: &mut Window| window.open_file(path.clone()));
        all.child(if is_chosen { one.fill(look.fill2) } else { one })
    });
    let all = row().key("names").grow(1.0).min_w(0.0).scroll_x().child(all);
    row().w_full().px(SIDE - 8.0).child(all)
}

fn empty(words: String, look: &Look) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(160.0)
        .center()
        .gap(8.0)
        .child(icon(&icons::FILE, ICON).color(look.mut_))
        .child(body(words, look.mut_))
}

/// The lines of the file at `at`. Only those that can be seen are built.
fn code(at: usize, count: usize, wide: f32, look: &Look) -> El {
    let look = *look;
    let one = move |window: &Window, line: usize| {
        let lines = window.tale.diffs.get(at).and_then(|diff| diff.lines.as_ref());
        let line = lines.and_then(|lines| lines.get(line));
        line.map_or_else(rune::el, |line| code_line(line, &look))
            .transition(Transition::none())
    };
    let all = col().key(format!("lines-{at}")).w(wide).virtual_rows(
        count,
        LINE,
        |_: &Window, line| format!("line-{line}").into(),
        one,
    );
    row().key("code").w_full().scroll_x().child(all)
}

fn code_line(line: &Line, look: &Look) -> El {
    let font = TextStyle {
        family: CODE,
        line_height: LINE,
        ..SMALL
    };
    let number = text(line.number.to_string()).font(font).color(look.mut_);
    let number = row().w(NUMBER).pr(SIDE).justify_end().child(number);
    let words = text(line.words.clone()).font(font).color(look.ink).selectable(true);
    let all = row().w_full().h(LINE).child(number).child(words);
    let all = match line.fate {
        Fate::Kept => all,
        Fate::Added => all
            .label(format!("Added: {}", line.words))
            .fill(blend(look.bg, look.add, 0.13)),
        Fate::Removed => all
            .label(format!("Removed: {}", line.words))
            .fill(blend(look.bg, look.del, 0.13)),
    };
    if line.apart {
        col().w_full().pt(12.0).child(all)
    } else {
        all
    }
}
