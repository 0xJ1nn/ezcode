//! The card that looks back at the commits of the branch.

use ez_protocol::{Commit, Commits};
use rune::{El, col, el, row, text};

use crate::board::Size;
use crate::cards::nothing;
use crate::look::{Look, SMALL_NUMBER, below, blend};
use crate::parts::body;
use crate::window::Window;

/// The days of a week, which stand below each other.
const WEEK: usize = 7;
/// How many weeks a half card holds, and a full one.
const FEW: usize = 15;
const MANY: usize = 24;

/// What stands inside the card, `wide` points wide.
pub fn commits(size: Size, wide: f32, window: &Window, look: &Look) -> El {
    // They are on their way.
    let Some(commits) = &window.tale.commits else {
        return el();
    };
    if commits.last.is_empty() {
        return nothing("No commits yet.", look);
    }
    let today = format!("{} today", commits.per_day.last().copied().unwrap_or(0));
    match size {
        Size::Half => {
            let feet = foot(today, format!("{FEW} weeks"), look).pt(4.0);
            col()
                .w_full()
                .grow(1.0)
                .child(calendar(commits, FEW, 2.0, wide, look))
                .child(col().w_full().grow(1.0).justify_end().child(feet))
        }
        Size::Wide => graph(&commits.last, look),
        Size::Full => col()
            .w_full()
            .child(calendar(commits, MANY, 3.0, wide, look).mt(4.0))
            .child(foot(format!("Last {MANY} weeks"), today, look).pt(8.0))
            .child(el().w_full().h(1.0).mt(12.0).mb(4.0).fill(look.hair))
            .child(graph(&commits.last, look)),
    }
}

/// Two facts at the ends of a line.
fn foot(left: String, right: String, look: &Look) -> El {
    let small = |words| text(words).font(SMALL_NUMBER).color(look.mut_);
    row()
        .w_full()
        .gap(8.0)
        .justify_between()
        .child(small(left))
        .child(small(right))
}

/// A square for each day, a column for each week. The last square is today.
fn calendar(commits: &Commits, weeks: usize, gap: f32, wide: f32, look: &Look) -> El {
    let from = commits.per_day.len().saturating_sub(weeks * WEEK);
    let days = &commits.per_day[from..];
    let side = (wide - gap * (weeks - 1) as f32) / weeks as f32;
    let square = |(place, count): (usize, &u32)| {
        let square = el().size(side, side).radius(2.0);
        let square = match count.div_ceil(2) {
            0 => square.fill(blend(look.bg, look.off, 0.55)),
            1 => square.fill(blend(look.bg, look.acc, 0.3)),
            2 => square.fill(blend(look.bg, look.acc, 0.52)),
            3 => square.fill(blend(look.bg, look.acc, 0.76)),
            _ => square.fill(look.acc).box_shadow(below(0.0, 8.0, look.acc.alpha(0.34))),
        };
        if from + place + 1 < commits.per_day.len() {
            return square;
        }
        let line = el().pin(Some(-2.5), Some(-2.5), Some(-2.5), Some(-2.5)).radius(4.5);
        square.child(line.border(1.5, look.ink))
    };
    let all = days.chunks(WEEK).enumerate().map(|(week, days)| {
        let days = days.iter().enumerate().map(|(day, count)| (week * WEEK + day, count));
        col().gap(gap).children(days.map(square))
    });
    row()
        .w_full()
        .gap(gap)
        .role("img")
        .label(format!("Commits a day, last {weeks} weeks"))
        .children(all)
}

/// The last commits on their line, the newest first.
fn graph(last: &[Commit], look: &Look) -> El {
    let one = |(place, commit): (usize, &Commit)| {
        let dot = el().size(8.0, 8.0).mx(4.0).radius(4.0).fill(look.mut_);
        let line = el()
            .pin(Some(7.0), Some(14.0), None, None)
            .size(1.0, 28.0)
            .fill(look.off);
        let line = (place + 1 < last.len()).then_some(line);
        let when = row()
            .min_w(40.0)
            .justify_end()
            .child(body(commit.when.clone(), look.mut_));
        row()
            .role("listitem")
            .w_full()
            .h(28.0)
            .gap(8.0)
            .center_y()
            .children(line)
            .child(dot)
            .child(body(commit.subject.clone(), look.ink).truncate().grow(1.0).min_w(0.0))
            .child(when)
    };
    let all = last.iter().enumerate().map(one);
    col().role("list").w_full().children(all)
}
