//! What ez wrote, block by block.

use rune::{El, TextStyle, col, el, row, text};

use crate::look::{ANSWER, BODY, CODE, Look, MEDIUM, SMALL, TITLE};
use crate::parts::runs;
use crate::session::{Block, Point, Run};

/// Sixty-eight figures of the text font: the longest line that reads well.
const WIDTH: f32 = 523.6;

/// The whole answer.
pub fn answer(blocks: &[Block], look: &Look) -> El {
    blocks
        .iter()
        .fold(col().w_full().gap(8.0), |all, block| all.child(one(block, look)))
}

fn one(block: &Block, look: &Look) -> El {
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
        Block::Code(lines) => code(lines, look),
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

/// Lines of code. They do not wrap: a long one scrolls.
fn code(lines: &str, look: &Look) -> El {
    let style = TextStyle {
        family: CODE,
        line_height: 20.0,
        ..SMALL
    };
    let words = text(lines.to_owned()).font(style).color(look.ink).selectable(true);
    let sheet = row().w_full().radius(look.corner(12.0)).fill(look.fill);
    sheet.child(row().grow(1.0).min_w(0.0).px(12.0).py(8.0).scroll_x().child(words))
}

fn table(rows: &[Vec<Vec<Run>>], look: &Look) -> El {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    let line = |at: usize, cells: &Vec<Vec<Run>>| {
        let style = if at == 0 { MEDIUM } else { BODY };
        let all = row().role("row").w_full().py(6.0).gap(16.0);
        let all = (0..wide).fold(all, |all, place| {
            let words = cells.get(place).map_or(&[][..], Vec::as_slice);
            all.child(
                runs(words, style, look)
                    .role("cell")
                    .flex_basis(0.0)
                    .grow(1.0)
                    .min_w(0.0),
            )
        });
        let under = el().w_full().h(1.0).fill(look.hair);
        col().w_full().child(all).child(under)
    };
    rows.iter()
        .enumerate()
        .fold(col().role("table").w_full(), |all, (at, cells)| {
            all.child(line(at, cells))
        })
}
