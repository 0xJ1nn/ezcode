//! A frame that is drawn on cell by cell, where what lies outside of it is left out.

use super::picture::Extent;
use super::shape::{Part, hash, len2, round};
use super::view::{Eye, View};
use super::{coding, picture};
use crate::loader::{Cell, Frame};

/// Puts a cell at the nearest place.
pub(super) fn stamp(frame: &mut Frame, x: f64, y: f64, cell: Cell) {
    let (x, y) = (round(x), round(y));
    if x < 0.0 || y < 0.0 {
        return;
    }
    if let Some(shown) = frame.rows.get_mut(y as usize).and_then(|row| row.get_mut(x as usize)) {
        *shown = cell;
    }
}

/// Puts ez, turning, into a square of `rows` with its corner at `(x, y)`.
pub(super) fn stamp_ez(frame: &mut Frame, x: f64, y: f64, rows: f64, phase: f64) {
    let extent = Extent {
        width: 1.5,
        height: 1.5,
        x: 0.0,
        y: 0.0,
    };
    let eye = Eye::new(View::spin(0.6, 0.5), coding::ez, phase * std::f64::consts::TAU);
    let turning = picture::draw(rows as u16 * 2, rows as u16, extent, |u, v| eye.look(u, v));
    for (row, j) in turning.rows.iter().zip(0_u16..) {
        for (cell, i) in row.iter().zip(0_u16..) {
            if cell.ch != ' ' {
                stamp(frame, x + f64::from(i), y + f64::from(j), *cell);
            }
        }
    }
}

/// Whether a cell is drawn when the picture thins out towards its corners.
pub(super) fn is_kept(i: f64, j: f64, cols: f64, rows: f64) -> bool {
    let (x, y) = ((i + 0.5) / cols * 2.0 - 1.0, (j + 0.5) / rows * 2.0 - 1.0);
    let kept = ((1.04 - len2(x * x.abs(), y * y * y * 0.8)) * 3.2).clamp(0.0, 1.0);
    kept > hash(i * 3.0 + 1.0, j * 7.0 + 2.0)
}

/// Puts rows of ramp characters with their corner at `(x, y)`; spaces are see-through.
pub(super) fn stamp_sprite(frame: &mut Frame, sprite: &[&str], x: f64, y: f64, part: Part) {
    for (line, j) in sprite.iter().zip(0_u32..) {
        for (ch, i) in line.chars().zip(0_u32..) {
            let step = crate::sdf::RAMP.iter().position(|one| *one == ch).unwrap_or(0);
            if step > 0 {
                let at = (round(x) + f64::from(i), round(y) + f64::from(j));
                stamp(frame, at.0, at.1, picture::cell(step, part));
            }
        }
    }
}
