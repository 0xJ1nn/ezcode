//! Falling blocks fill a board, and ez is the piece that clears it.

use super::canvas::stamp;
use super::picture::cell;
use super::shape::{Part, round};
use crate::loader::Frame;

/// The pieces in the order they fall. They fill nine columns of ten; the last one is ez.
const PIECES: [([[u8; 2]; 4], f64); 10] = [
    ([[0, 0], [1, 0], [2, 0], [1, 1]], 8.0),
    ([[7, 0], [8, 0], [7, 1], [8, 1]], 6.0),
    ([[4, 0], [5, 0], [4, 1], [4, 2]], 7.0),
    ([[3, 0], [3, 1], [3, 2], [2, 1]], 9.0),
    ([[9, 0], [9, 1], [9, 2], [9, 3]], 5.0),
    ([[0, 1], [0, 2], [0, 3], [1, 2]], 6.0),
    ([[4, 3], [5, 3], [5, 2], [5, 1]], 9.0),
    ([[7, 2], [8, 2], [7, 3], [8, 3]], 7.0),
    ([[1, 3], [2, 3], [3, 3], [2, 2]], 8.0),
    ([[6, 0], [6, 1], [6, 2], [6, 3]], 8.0),
];
const EZ: usize = PIECES.len() - 1;
const HIGH: f64 = 10.0;
/// How long a piece falls, and when the full rows go.
const FALL: f64 = 0.083;
const CLEAR: f64 = 0.87;

struct Board {
    /// Rows of one block; it is twice as many columns wide.
    size: f64,
    left: f64,
    floor: f64,
}

pub(super) fn last_block(cols: u16, rows: u16, phase: f64) -> Frame {
    let mut frame = Frame::blank(cols, rows);
    let size = ((f64::from(rows) - 1.0) / HIGH).floor().max(1.0);
    let board = Board {
        size,
        left: ((f64::from(cols) - 20.0 * size) / 2.0).floor(),
        floor: f64::from(rows) - 1.0,
    };
    board.draw_walls(&mut frame);
    for (number, (blocks, weight)) in PIECES.into_iter().enumerate() {
        let ez = number == EZ;
        let q = (phase - number as f64 * FALL) / FALL;
        if q < 0.0 && !ez {
            continue;
        }
        let up = board.height(q, ez);
        let part = if ez { Part::Accent } else { Part::Ink };
        for [x, y] in blocks.map(|block| block.map(f64::from)) {
            if phase > CLEAR {
                if (x - 6.0).abs() >= (phase - CLEAR) / 0.1 * 8.0 {
                    board.draw_block(&mut frame, x, y, 9.0, part);
                }
            } else if y + up < HIGH {
                board.draw_block(&mut frame, x, y + up, weight, part);
            }
        }
    }
    frame
}

impl Board {
    /// How far above its place a piece is. ez waits at the top from the start and falls faster and faster.
    fn height(&self, q: f64, ez: bool) -> f64 {
        const WAITS: f64 = 6.0;
        let halves = if self.size > 1.0 { 2.0 } else { 1.0 };
        if q < 0.0 {
            WAITS
        } else if q >= 1.0 {
            0.0
        } else if ez {
            ((1.0 - q * q) * WAITS * halves).floor() / halves
        } else {
            ((1.0 - q) * (HIGH + 1.0) * halves).floor() / halves
        }
    }

    fn draw_walls(&self, frame: &mut Frame) {
        let wall = cell(2, Part::Shade);
        for j in (0..=self.floor as u32).map(f64::from) {
            stamp(frame, self.left - 1.0, j, wall);
            stamp(frame, self.left + 20.0 * self.size, j, wall);
        }
        for i in (0..20 * self.size as u32 + 2).map(f64::from) {
            stamp(frame, self.left - 1.0 + i, self.floor, wall);
        }
    }

    /// A block with a light top and a dark right edge.
    fn draw_block(&self, frame: &mut Frame, x: f64, y: f64, weight: f64, part: Part) {
        let size = self.size;
        for j in (0..size as u32).map(f64::from) {
            for i in (0..2 * size as u32).map(f64::from) {
                let shade = if size > 1.0 {
                    let top = if j == size - 1.0 { 1.0 } else { 0.0 };
                    top - if i == 2.0 * size - 1.0 { 3.0 } else { 0.0 }
                } else {
                    i * -2.0
                };
                let at = (self.left + x * 2.0 * size + i, self.floor - 1.0 - round(y * size) - j);
                stamp(frame, at.0, at.1, cell((weight + shade).clamp(1.0, 9.0) as usize, part));
            }
        }
    }
}
