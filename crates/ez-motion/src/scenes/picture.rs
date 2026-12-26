//! From rays to cells: one ray for each cell, and four more where an edge runs through it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, OnceLock};
use std::thread::{self, available_parallelism};

use super::shape::Part;
use super::view::Spot;
use crate::loader::{Cell, Frame, Tone};
use crate::sdf::RAMP;

/// Width of a cell against its height.
pub(super) const ASPECT: f64 = 0.5;

/// A scene's own size and middle, in the units of its rays.
#[derive(Debug, Clone, Copy)]
pub(super) struct Extent {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) x: f64,
    pub(super) y: f64,
}

/// The tone of a cell on the ramp, from 1 to 9.
pub(super) fn tone(step: usize, part: Part) -> Tone {
    match (part, step) {
        (Part::Accent, _) => Tone::Accent,
        (Part::Shade, _) | (Part::Ink, ..4) => Tone::Dim,
        (Part::Ink, 4..7) => Tone::Text,
        (Part::Ink, 7..) => Tone::Ink,
    }
}

/// A cell of the ramp.
pub(super) fn cell(step: usize, part: Part) -> Cell {
    Cell::new(RAMP[step.clamp(1, 9)], tone(step, part))
}

/// A cell that shows a character of its own, as heavy as a step of the ramp.
pub(super) fn letter(step: usize, part: Part, ch: char) -> Cell {
    Cell::new(ch, tone(step, part))
}

/// Draws what `look` sees through each cell of a picture.
pub(super) fn draw(cols: u16, rows: u16, extent: Extent, look: impl Fn(f64, f64) -> Option<Spot> + Sync) -> Frame {
    let high = extent.height / f64::from(rows);
    let wide = high * ASPECT;
    let (half_w, half_h) = (f64::from(cols) / 2.0, f64::from(rows) / 2.0);
    let look = |i: f64, j: f64| look((i - half_w) * wide + extent.x, (half_h - j) * high + extent.y);
    let middles = each_row(rows, |j| -> Vec<Option<Spot>> {
        let row = 0..cols;
        row.map(|i| look(f64::from(i) + 0.5, f64::from(j) + 0.5)).collect()
    });
    let drawn = each_row(rows, |j| -> Vec<Cell> {
        let row = (0..cols).map(usize::from);
        row.map(|i| {
            let found = if is_even(&middles, i, usize::from(j)) {
                middles[usize::from(j)][i].map(|spot| (spot, 1.0))
            } else {
                corners(&look, i as f64, f64::from(j))
            };
            found.map_or(Cell::BLANK, |(spot, cover)| {
                let step = 1 + ((spot.light * (0.45 + 0.55 * cover) * 9.0) as usize).min(8);
                cell(step, spot.part)
            })
        })
        .collect()
    });
    Frame {
        width: cols,
        height: rows,
        rows: drawn,
    }
}

/// How many threads draw one picture.
static HANDS: LazyLock<usize> = LazyLock::new(|| available_parallelism().map_or(1, usize::from).min(8));

/// Makes every row. Rays are slow and do not need each other, so all threads take rows until none is left.
fn each_row<T: Send + Sync>(rows: u16, make: impl Fn(u16) -> T + Sync) -> Vec<T> {
    let made: Vec<OnceLock<T>> = (0..rows).map(|_| OnceLock::new()).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        loop {
            let row = next.fetch_add(1, Ordering::Relaxed);
            let Some(slot) = made.get(row) else { return };
            slot.get_or_init(|| make(row as u16));
        }
    };
    thread::scope(|scope| {
        for _ in 1..*HANDS {
            // Where no more threads are allowed, this one draws the rest.
            if thread::Builder::new().spawn_scoped(scope, work).is_err() {
                break;
            }
        }
        work();
    });
    made.into_iter().filter_map(OnceLock::into_inner).collect()
}

/// Whether a cell and the four around it show the same.
fn is_even(middles: &[Vec<Option<Spot>>], i: usize, j: usize) -> bool {
    let at = |i: Option<usize>, j: Option<usize>| *middles.get(j?)?.get(i?)?;
    let around = [
        at(Some(i), j.checked_add(1)),
        at(i.checked_add(1), Some(j)),
        at(Some(i), j.checked_sub(1)),
        at(i.checked_sub(1), Some(j)),
    ];
    around.into_iter().all(|other| match (middles[j][i], other) {
        (None, None) => true,
        (Some(a), Some(b)) => a.part == b.part && (a.light - b.light).abs() < 0.12,
        (Some(_), None) | (None, Some(_)) => false,
    })
}

/// What most of a cell on an edge belongs to, how light that is, and how much of the cell is covered.
fn corners(look: &impl Fn(f64, f64) -> Option<Spot>, i: f64, j: f64) -> Option<(Spot, f64)> {
    let four = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    let hits: Vec<Spot> = four.into_iter().filter_map(|(x, y)| look(i + x, j + y)).collect();
    let of = |part: Part| hits.iter().filter(move |hit| hit.part == part);
    let mut most = Part::Ink;
    for part in [Part::Accent, Part::Shade] {
        if of(part).count() > of(most).count() {
            most = part;
        }
    }
    let count = of(most).count();
    if count == 0 {
        return None;
    }
    let light = of(most).map(|hit| hit.light).sum::<f64>() / count as f64;
    Some((Spot { light, part: most }, hits.len() as f64 / 4.0))
}
