//! Scenes made of code: it streams around ez, rains over the logo and lines a tunnel.

use std::f64::consts::TAU;

use super::canvas::{is_kept, stamp, stamp_ez};
use super::code_text::{LINES, TIGHT, at};
use super::logo::ICON_FIELD;
use super::picture::letter;
use super::shape::{Part, hash, len2, round};
use crate::loader::{Cell, Frame};

/// Every character of an object becomes one of the code that runs through it.
pub(super) fn fill_with_code(frame: &mut Frame, phase: f64) {
    for (j, row) in frame.rows.iter_mut().enumerate() {
        let line = &TIGHT[j % TIGHT.len()];
        let shift = (phase * line.len() as f64 * 2.0).floor();
        for (i, cell) in row.iter_mut().enumerate().filter(|(_, cell)| cell.ch != ' ') {
            (cell.ch, _) = at(line, i as f64 - shift);
        }
    }
}

/// A band of code passes over an object and leaves it as it was.
pub(super) fn pass_code(frame: &mut Frame, phase: f64) {
    let head = (phase * 2.0 % 1.0) * 1.7 - 0.2;
    let tick = (phase * 90.0).floor();
    let cols = f64::from(frame.width);
    for (row, j) in frame.rows.iter_mut().zip(0_u16..) {
        for (cell, i) in row.iter_mut().zip(0_u16..).filter(|(cell, _)| cell.ch != ' ') {
            let (i, j) = (f64::from(i), f64::from(j));
            let behind = head - i / cols;
            if behind > 0.0 && behind < 0.16 && hash(i + tick * 7.0, j) > behind * 5.0 {
                let line = &TIGHT[(i * 5.0 + j * 3.0 + tick) as usize % TIGHT.len()];
                (cell.ch, _) = at(line, (i + j * 7.0) % 30.0);
            }
        }
    }
}

/// Code flows around ez as water flows around a stone.
pub(super) fn river(cols: u16, rows: u16, phase: f64) -> Frame {
    let mut frame = Frame::blank(cols, rows);
    let (c, r, a) = (f64::from(cols), f64::from(rows), phase * TAU);
    let stone = r * 0.33;
    for j in 0..rows {
        for i in 0..cols {
            let (i, j) = (f64::from(i), f64::from(j));
            let (x, y) = ((i + 0.5 - c / 2.0) * 0.5, j + 0.5 - r / 2.0);
            let q = len2(x, y);
            if q < stone * 1.04 || !is_kept(i, j, c, r) {
                continue;
            }
            let y = y + r * 0.055 * (x * 0.21 - a * 2.0).sin() * (1.0 - stone / q);
            let current = round(y * (1.0 - stone * stone / q / q)) + 40.0;
            let line = &LINES[(current * 5.0).rem_euclid(LINES.len() as f64) as usize];
            let speed = 1.0 + current.rem_euclid(2.0);
            let along = x * (1.0 + stone * stone / q / q) * 2.0 + 900.0 - phase * line.len() as f64 * speed;
            let (ch, weight) = at(line, along.floor() + current * 17.0);
            if ch != ' ' {
                let faint = current.rem_euclid(3.0) == 1.0;
                let weight = if faint { weight.min(3) } else { weight };
                stamp(&mut frame, i, j, letter(weight, Part::Ink, ch));
            }
        }
    }
    let high = round(stone * 1.75).max(4.0);
    stamp_ez(
        &mut frame,
        round((c - high * 2.0) / 2.0),
        round((r - high) / 2.0),
        high,
        phase,
    );
    frame
}

/// Code falls, and where it passes the logo it stays lit.
pub(super) fn rain(cols: u16, rows: u16, phase: f64) -> Frame {
    let mut frame = Frame::blank(cols, rows);
    let (c, r) = (f64::from(cols), f64::from(rows));
    let scale = (2.7 / (c * 0.5 * 0.72)).max(1.62 / r / 0.92);
    for i in 0..cols {
        let i = f64::from(i);
        let h = hash(i, 3.0);
        let speed = 1.0 + (hash(i, 4.0) * 3.0).floor();
        let long = r * (0.5 + h);
        let head = |late: f64| ((late + phase * speed) % 1.0) * (r + long);
        let heads = [head(h * 9.0), head(h * 5.0 + 0.5)];
        let line = &TIGHT[i as usize % TIGHT.len()];
        for j in 0..rows {
            let j = f64::from(j);
            let (x, y) = ((i + 0.5 - c / 2.0) * 0.5 * scale, (r / 2.0 - j - 0.5) * scale);
            let (ink, accent) = (ICON_FIELD.ink.at(x, y), ICON_FIELD.accent.at(x, y));
            let behind = heads.map(|head| if head - j < 0.0 { 99.0 } else { head - j });
            let behind = behind[0].min(behind[1]) / long;
            let flicker = if hash(i, j) > 0.85 {
                (phase * 40.0 + h * 40.0).floor()
            } else {
                0.0
            };
            let (ch, _) = at(line, j * 3.0 + i * 5.0 + flicker);
            let cell = if accent < 0.0 || ink < 0.0 {
                let part = if accent < 0.0 { Part::Accent } else { Part::Ink };
                letter(if behind < 0.12 { 9 } else { 8 }, part, ch)
            } else if behind < 1.0 && i % 3.0 == 0.0 && ink.min(accent) > 0.1 && is_kept(i, j, c, r) {
                if behind < 0.05 {
                    letter(7, Part::Ink, ch)
                } else {
                    letter(1, Part::Shade, ch)
                }
            } else {
                continue;
            };
            stamp(&mut frame, i, j, cell);
        }
    }
    frame
}

/// Frames of code come closer, with ez at the far end.
pub(super) fn tunnel(cols: u16, rows: u16, phase: f64) -> Frame {
    const FRAMES: i32 = 15;
    let mut frame = Frame::blank(cols, rows);
    let (c, r, a) = (f64::from(cols), f64::from(rows), phase * TAU);
    for k in (0..FRAMES).rev().map(f64::from) {
        let z = (k + 1.0 - (phase * 36.0) % 1.0) / f64::from(FRAMES);
        let number = (k + (phase * 36.0).floor()) % 36.0;
        let near = 0.15 / (z * z * 0.55 + z * 0.42 + 0.02);
        let half = (near * r * 1.02, near * r * 0.5);
        if half.1 >= r * 0.17 {
            let middle = (
                c / 2.0 + (a + z * 2.6).sin() * c * 0.06 * z,
                r / 2.0 + (a * 2.0 + z * 2.6).cos() * r * 0.07 * z,
            );
            let gap = round(half.1 / r * 3.2).max(1.0);
            draw_ring(&mut frame, middle, half, Ring { z, number, phase, gap });
        }
    }
    let high = round(r * 0.26).max(3.0);
    let x = round(c / 2.0 + (a + 2.6).sin() * c * 0.05 - high);
    let y = round(r / 2.0 + (a * 2.0 + 2.6).cos() * r * 0.05 - high / 2.0);
    for j in 0..high as u32 {
        for i in 0..high as u32 * 2 {
            stamp(&mut frame, x + f64::from(i), y + f64::from(j), Cell::BLANK);
        }
    }
    stamp_ez(&mut frame, x, y, high, phase);
    frame
}

/// One frame of the tunnel: how far off it is, which one, when, and the cells between two of its characters.
struct Ring {
    z: f64,
    number: f64,
    phase: f64,
    gap: f64,
}

fn draw_ring(frame: &mut Frame, (cx, cy): (f64, f64), (hw, hh): (f64, f64), ring: Ring) {
    let (weight, part) = match ring.z {
        ..0.3 => (9, Part::Ink),
        ..0.5 => (7, Part::Ink),
        ..0.72 => (5, Part::Ink),
        _ => (2, Part::Shade),
    };
    let line = &TIGHT[(ring.number * 5.0) as usize % TIGHT.len()];
    let way = if ring.number % 2.0 == 0.0 { -1.0 } else { 1.0 };
    let shift = (ring.phase * 72.0).floor() * way;
    let mut count = 0.0;
    let mut put = |x: f64, y: f64| {
        let (ch, _) = at(line, count + shift);
        stamp(frame, cx + x, cy + y, letter(weight, part, ch));
        count += 1.0;
    };
    let down = round(ring.gap / 2.0).max(1.0);
    let steps = |from: f64, to: f64, by: f64| {
        std::iter::successors(Some(from), move |at| Some(at + by)).take_while(move |at| *at <= to)
    };
    steps(-hw, hw, ring.gap).for_each(|x| put(x, -hh));
    steps(-hh + 1.0, hh, down).filter(|y| *y < hh).for_each(|y| put(hw, y));
    steps(-hw, hw, ring.gap).for_each(|x| put(-x, hh));
    steps(-hh + 1.0, hh, down)
        .filter(|y| *y < hh)
        .for_each(|y| put(-hw, -y));
}
