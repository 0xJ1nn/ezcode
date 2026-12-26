//! ez shoots bugs, in the way of the old arcade games. They come back before the loop is over.

use std::f64::consts::TAU;

use super::canvas::{stamp, stamp_sprite};
use super::picture::{cell, letter};
use super::shape::{Part, ease, hash, round};
use crate::loader::Frame;

type Sprite = &'static [&'static str];

/// How large everything is drawn: with details, or only just.
struct Look {
    /// The rows of bugs from the top, each in its two poses.
    bugs: &'static [[Sprite; 2]],
    ship: Sprite,
    wide: f64,
    gap: f64,
    tall: f64,
    sway: f64,
    /// Rows from the ship to the bottom.
    ground: f64,
}

const SMALL_BUG: [Sprite; 2] = [&["#*@*#", " = = "], &["#*@*#", "=   ="]];
const LARGE: Look = Look {
    bugs: &[
        [
            &[" @     @ ", "%@@###@@%", "  @%*%@  "],
            &["@       @", "%@@###@@%", "  @%*%@  "],
        ],
        [
            &[" =*@@@*= ", "*@ @@@ @*", " +*   *+ "],
            &[" =*@@@*= ", "*@ @@@ @*", "  *+ +*  "],
        ],
        [
            &["#  ***  #", "###%@%###", " #=   =# "],
            &["   ***   ", " ##%@%## ", "# #= =# #"],
        ],
    ],
    ship: &["    @    ", "   @@@   ", "@ @@%@@ @", "@@@@ @@@@"],
    wide: 9.0,
    gap: 12.0,
    tall: 4.0,
    sway: 2.6,
    ground: 4.0,
};
const SMALL: Look = Look {
    bugs: &[SMALL_BUG, SMALL_BUG],
    ship: &["  @  ", "@@@@@"],
    wide: 5.0,
    gap: 7.0,
    tall: 3.0,
    sway: 1.6,
    ground: 2.0,
};
/// From this height on there is room for the large ones and the score.
const LARGE_ROWS: f64 = 19.0;
/// How long a shot flies.
const FLIGHT: f64 = 0.034;

/// The game at one moment.
struct Hunt {
    cols: f64,
    rows: f64,
    phase: f64,
    look: &'static Look,
    /// Bugs in one row.
    row: usize,
    /// How many are hit in a loop.
    kills: usize,
    /// The bugs in the order they are hit.
    order: Vec<usize>,
    top: f64,
}

pub(super) fn bug_hunt(cols: u16, rows: u16, phase: f64) -> Frame {
    let (c, r) = (f64::from(cols), f64::from(rows));
    let large = r >= LARGE_ROWS;
    let look = if large { &LARGE } else { &SMALL };
    let row = ((c - 6.0) / look.gap).floor().clamp(1.0, 7.0) as usize;
    let mut order: Vec<usize> = (0..row * look.bugs.len()).collect();
    order.sort_by(|a, b| hash(*a as f64, 9.0).total_cmp(&hash(*b as f64, 9.0)));
    let hunt = Hunt {
        cols: c,
        rows: r,
        phase,
        look,
        row,
        kills: order.len().saturating_sub(4).clamp(1, 14),
        order,
        top: if large { 2.0 + ((r - 21.0) / 3.0).floor() } else { 0.0 },
    };
    let mut frame = Frame::blank(cols, rows);
    hunt.draw_stars(&mut frame);
    for turn in 0..hunt.order.len() {
        hunt.draw_bug(&mut frame, turn);
    }
    let shots = hunt.draw_ship(&mut frame);
    if large {
        write(&mut frame, 1.0, "1UP", 9);
        write(&mut frame, 5.0, &format!("{:06}", shots * 150), 5);
        write(&mut frame, c - 10.0, "HI 013370", 5);
    }
    frame
}

fn write(frame: &mut Frame, x: f64, text: &str, weight: usize) {
    for (ch, i) in text.chars().zip(0_u32..) {
        if ch != ' ' {
            stamp(frame, x + f64::from(i), 0.0, letter(weight, Part::Ink, ch));
        }
    }
}

/// When the bug with this turn is hit.
fn hit_at(turn: usize) -> f64 {
    0.07 + turn as f64 * 0.052
}

impl Hunt {
    /// The left edge of a bug as its row sways.
    fn bug_x(&self, bug: usize, phase: f64) -> f64 {
        let look = self.look;
        let left = (self.cols - self.row as f64 * look.gap + look.gap - look.wide) / 2.0;
        left + (bug % self.row) as f64 * look.gap + look.sway * (phase * TAU * 3.0).sin()
    }

    fn bug_y(&self, bug: usize) -> f64 {
        self.top + (bug / self.row) as f64 * self.look.tall
    }

    fn draw_stars(&self, frame: &mut Frame) {
        let count = (self.cols * self.rows / 42.0).ceil() as u32;
        for i in (0..count).map(f64::from) {
            let h = hash(i, 1.0);
            let size = 1.0 + (h * 3.0).floor();
            let y = (hash(i, 2.0) * self.rows + self.phase * self.rows * size) % self.rows;
            stamp(frame, h * self.cols, y, cell(size as usize, Part::Shade));
        }
    }

    fn draw_bug(&self, frame: &mut Frame, turn: usize) {
        let (p, bug) = (self.phase, self.order[turn]);
        let (mut x, mut y) = (self.bug_x(bug, p), self.bug_y(bug));
        let back = 0.83 + 0.1 * (turn as f64 / self.order.len() as f64);
        if turn < self.kills {
            let hit = hit_at(turn);
            if p > hit && p < back {
                self.draw_blast(frame, bug, hit);
                return;
            }
            if p >= back {
                let away = 1.0 - ease((p - back) / 0.07);
                x += (away * 5.0 + bug as f64).sin() * 12.0 * away;
                y -= away * (y + 5.0);
            }
        } else if turn < self.kills + 2 {
            let dive = (turn - self.kills) as f64;
            let q = (p - 0.22 - dive * 0.3) / 0.2;
            if q > 0.0 && q < 1.0 {
                let way = if turn.is_multiple_of(2) { -1.0 } else { 1.0 };
                x += (q * TAU).sin() * self.cols * 0.16 * way;
                y = if q < 0.72 {
                    y + ease(q / 0.72) * (self.rows + 2.0 - y)
                } else {
                    -4.0 + ease((q - 0.72) / 0.28) * (y + 4.0)
                };
            }
        }
        let pose = (p * 24.0) as usize % 2;
        stamp_sprite(frame, self.look.bugs[bug / self.row][pose], x, y, Part::Ink);
    }

    fn draw_blast(&self, frame: &mut Frame, bug: usize, hit: f64) {
        let q = (self.phase - hit) / 0.035;
        if q >= 1.0 {
            return;
        }
        let wide = self.look.wide;
        for spark in 0..14 {
            let (s, c) = (f64::from(spark) / 14.0 * TAU + bug as f64).sin_cos();
            let x = self.bug_x(bug, hit) + wide / 2.0 + c * q * wide * 0.7;
            let weight = (9.0 - (q * 7.0).floor()).max(2.0) as usize;
            stamp(frame, x, self.bug_y(bug) + 1.0 + s * q * 2.4, cell(weight, Part::Ink));
        }
    }

    /// Where the ship stands to hit the bug with this turn.
    fn aim(&self, turn: usize) -> f64 {
        let turn = turn % self.kills;
        self.bug_x(self.order[turn], hit_at(turn))
    }

    /// Draws the ship and its shots, and counts the shots so far.
    fn draw_ship(&self, frame: &mut Frame) -> usize {
        let (p, y) = (self.phase, self.rows - self.look.ground);
        let fired = (0..self.kills).take_while(|turn| p > hit_at(*turn) - FLIGHT).count();
        let (from, was) = match fired.checked_sub(1) {
            Some(last) => (hit_at(last) - FLIGHT + 0.006, self.aim(last)),
            None => (-0.1, self.aim(0)),
        };
        let to = if fired < self.kills {
            hit_at(fired) - FLIGHT
        } else {
            1.0
        };
        let x = was + (self.aim(fired) - was) * ease((p - from) / (to - from));
        for turn in 0..self.kills {
            let q = (p - hit_at(turn) + FLIGHT) / FLIGHT;
            if (0.0..1.0).contains(&q) {
                let x = self.aim(turn) + (self.look.wide - 1.0) / 2.0;
                let up = y - 1.0 - q * (y - 2.0 - self.bug_y(self.order[turn]));
                stamp(frame, x, up, cell(9, Part::Accent));
                stamp(frame, x, up + 1.0, cell(6, Part::Accent));
            }
        }
        stamp_sprite(frame, self.look.ship, round(x), y, Part::Accent);
        fired
    }
}
