//! What ez wrote, block by block.

use rune::{El, GridTrack, TextStyle, Tx, col, el, icon, row, text};

use crate::icons;
use crate::look::{ANSWER, BODY, CODE, Look, SMALL, TITLE};
use crate::parts::{icon_button, runs};
use crate::session::{Block, Point, Run};
use crate::window::Window;

/// Sixty-eight figures of the text font: the longest line that reads well.
const WIDTH: f32 = 523.6;

/// The space under a block that `next` follows. A card has as much around it as a part of the conversation.
pub fn space(block: &Block, next: &Block) -> f32 {
    let is_card = |block: &Block| matches!(block, Block::Code { .. } | Block::Table(_));
    if is_card(block) || is_card(next) { 24.0 } else { 8.0 }
}

/// About how high a block is before it is drawn, and rather less than more.
pub fn guess(block: &Block) -> f32 {
    let lines = |words: &[Run], wide: usize| {
        let letters = |run: &Run| match run {
            Run::Plain(words) | Run::Strong(words) | Run::Code(words) => words.len(),
        };
        (words.iter().map(letters).sum::<usize>() / wide + 1) as f32
    };
    match block {
        Block::Text(words) | Block::Quote(words) => ANSWER.line_height * lines(words, 80),
        Block::Heading(words) => TITLE.line_height * lines(words, 70),
        Block::List(points) => {
            let high = |point: &Point| 4.0 + ANSWER.line_height * lines(&point.words, 80);
            points.iter().map(high).sum()
        }
        Block::Code { lines, .. } => 48.0 + 20.0 * lines.lines().count().max(1) as f32,
        Block::Table(rows) => 36.0 * rows.len() as f32,
        Block::Rule => 17.0,
    }
}

/// One block of an answer.
pub fn block(block: &Block, look: &Look) -> El {
    match block {
        Block::Text(words) => runs(words, ANSWER, look).max_w(WIDTH),
        Block::Heading(words) => runs(words, TITLE, look).role("heading").max_w(WIDTH),
        Block::List(points) => points
            .iter()
            .fold(col().role("list").max_w(WIDTH).gap(4.0), |all, item| {
                all.child(point(item, look))
            }),
        Block::Quote(words) => row()
            .max_w(WIDTH)
            .gap(8.0)
            .child(el().w(2.0).h_full().radius(2.0).fill(look.hair))
            .child(runs(words, ANSWER, look).color(look.mut_).grow(1.0)),
        Block::Code { title, lines } => code(title, lines, look),
        Block::Table(rows) => table(rows, look),
        Block::Rule => el().w_full().max_w(WIDTH).h(1.0).my(8.0).fill(look.hair),
    }
}

fn point(point: &Point, look: &Look) -> El {
    let words = runs(&point.words, ANSWER, look);
    let line = row().role("listitem").pl(16.0 * point.depth as f32);
    match &point.marker {
        Some(marker) => line
            .gap(4.0)
            .child(text(marker.clone()).font(ANSWER).color(look.mut_).min_w(12.0))
            .child(words.grow(1.0)),
        None => {
            let dot = el().absolute(2.0, 9.0).size(4.0, 4.0).radius(2.0).fill(look.mut_);
            line.child(col().w_full().pl(16.0).child(dot).child(words))
        }
    }
}

/// The sheet that code and tables lie on.
fn card(look: &Look) -> El {
    col()
        .w_full()
        .radius(look.corner(12.0))
        .clip_rounded(look.corner(12.0))
        .fill(look.bg)
        .border(1.0, look.hair)
}

/// Lines of code under the name of their file or language. They do not wrap: a long one scrolls.
fn code(title: &str, lines: &str, look: &Look) -> El {
    let style = TextStyle {
        family: CODE,
        line_height: 20.0,
        ..SMALL
    };
    let words = text(lines.to_owned()).font(style).color(look.ink).selectable(true);
    let sign = if title.contains(['.', '/']) {
        &icons::FILE
    } else {
        &icons::TERM
    };
    let copied = lines.to_owned();
    let copy =
        icon_button("copy", &icons::COPY, "Copy", look.mut_, look).on_press(move |window: &mut Window, tx: &mut Tx| {
            tx.copy(copied.clone());
            window.say("Copied".to_owned(), false, tx);
        });
    let head = row()
        .w_full()
        .h(36.0)
        .pl(12.0)
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .child(icon(sign, 14.0).color(look.mut_))
        .child(text(title.to_owned()).font(SMALL).color(look.mut_).truncate().grow(1.0))
        .child(copy);
    let lines = row().w_full().min_w(0.0).px(12.0).pb(12.0).scroll_x().child(words);
    card(look).child(head).child(lines)
}

/// Whether a column holds only numbers, with or without their unit.
fn counts(rows: &[Vec<Vec<Run>>], place: usize) -> bool {
    let number = |cells: &Vec<Vec<Run>>| match cells.get(place).and_then(|runs| runs.first()) {
        Some(Run::Plain(words) | Run::Strong(words) | Run::Code(words)) => {
            let words = words.trim_start_matches(['+', '-', '\u{2212}', '$', '\u{20ac}']);
            words.starts_with(|first: char| first.is_ascii_digit())
        }
        None => false,
    };
    rows.len() > 1 && rows[1..].iter().all(number)
}

/// A table. Each column is as wide as its longest cell, the last one takes the rest, and a wide table scrolls.
fn table(rows: &[Vec<Vec<Run>>], look: &Look) -> El {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut tracks = vec![GridTrack::max_content(); wide];
    if let Some(last) = tracks.last_mut() {
        *last = GridTrack::new(160.0, 1.0);
    }
    let ends: Vec<bool> = (0..wide).map(|place| counts(rows, place)).collect();
    let mut all = el()
        .role("table")
        .row_count(rows.len())
        .column_count(wide)
        .min_w_frac(1.0)
        .grid_columns(&tracks);
    for (at, cells) in rows.iter().enumerate() {
        let (style, ink, role) = if at == 0 {
            (SMALL, look.mut_, "columnheader")
        } else {
            (BODY, look.ink, "cell")
        };
        for (place, end) in ends.iter().enumerate() {
            let words = runs(cells.get(place).map_or(&[][..], Vec::as_slice), style, look).color(ink);
            let words = if place + 1 == wide { words } else { words.single_line() };
            let cell = row().role(role).row_index(at + 1).column_index(place + 1);
            let cell = cell.px(12.0).py(8.0).child(words);
            let cell = if *end { cell.justify_end() } else { cell };
            all = all.child(if at == 0 {
                cell
            } else {
                cell.border_sides([1.0, 0.0, 0.0, 0.0], look.hair)
            });
        }
    }
    card(look).child(row().w_full().min_w(0.0).scroll_x().child(all))
}
