//! Objects of getting there: targets, summits and the last piece.

use std::f64::consts::{PI, TAU};

use super::shape::{
    Near, P3, Part, block, block_round, cone, cube, drum, ease, egg, len2, len3, outline, rod, round, slab, slice, turn,
};

pub(super) fn target(near: &mut Near, [x, y, z]: P3, a: f64) {
    let r = len2(x, y);
    let dark = (r / 0.25).floor() % 2.0 != 0.0;
    let (raised, part) = if dark { (0.0, Part::Shade) } else { (0.035, Part::Ink) };
    near.add((r - 1.0).max((z + 0.1).abs() - 0.1 - raised) * 0.8, part);
    let p = a / TAU * 2.0 % 1.0;
    let away = if p < 0.22 {
        1.1 * (1.0 - p / 0.22) * (1.0 - p / 0.22)
    } else if p > 0.9 {
        1.1 * ease((p - 0.9) / 0.1)
    } else {
        0.0
    };
    let shake = if p > 0.22 && p < 0.5 {
        0.1 * ((p - 0.22) * 90.0).sin() * (0.5 - p) * 3.0
    } else {
        0.0
    };
    let (y, z) = turn(y - shake * z * 0.3, z - away * 0.9, -0.3);
    let q = z - 0.02;
    near.accent(cone([x, y, q], [0.0; 3], [0.0, 0.0, 0.22], 0.03, 0.09));
    near.accent(rod([x, y, q], [0.0, 0.0, 0.22], [0.0, 0.0, 0.85], 0.09));
    let (c, feather) = (len2(x, y), x.abs().min(y.abs()));
    let tail = (feather - 0.04).max(c - 0.32).max((q - 0.98).abs() - 0.2 + c * 0.2);
    near.accent(tail * 0.8);
}

pub(super) fn summit(near: &mut Near, [x, y, z]: P3, a: f64) {
    let jag = 0.16 * (((z.atan2(x) / TAU * 10.0 + 10.0) % 1.0) * 2.0 - 1.0).abs();
    let peaks = [
        (0.0, 0.0, 0.78, 0.5, 0.26),
        (-0.66, 0.34, 0.1, 0.95, -0.3),
        (0.7, 0.26, -0.1, 0.2, -0.46),
    ];
    for (u, v, top, turned, snow) in peaks {
        let (p, q) = turn(x - u, z - v, turned);
        let (r, _, _) = slice(p, q, 4.0);
        let peak = (r * 0.74 + (y - top) * 0.67).max(-0.8 - y);
        let line = (y - snow - jag).abs() < 0.045;
        near.add(peak * 0.95, if line { Part::Shade } else { Part::Ink });
    }
    near.ink(rod([x, y, z], [0.0, 0.66, 0.0], [0.0, 1.4, 0.0], 0.04));
    let wind = 0.07 * (x * 7.0 - a * 6.0).sin() * (x * 3.0).clamp(0.0, 1.0);
    let flag = block_round([x - 0.34, y - 1.16, z - wind], [0.32, 0.21, 0.035], 0.01);
    near.accent(flag * 0.7);
}

pub(super) fn trophy(near: &mut Near, [x, y, z]: P3, a: f64) {
    const CUP: [[f64; 2]; 10] = [
        [0.0, 0.82],
        [0.62, 0.82],
        [0.6, 0.45],
        [0.46, 0.12],
        [0.13, -0.08],
        [0.1, -0.4],
        [0.28, -0.48],
        [0.44, -0.5],
        [0.44, -0.88],
        [0.0, -0.88],
    ];
    let plate = (y + 0.68).abs() < 0.06 && z > 0.0 && x.abs() < 0.24;
    let cup = outline(len2(x, z), y, &CUP).max(-egg([x, y - 0.85, z], [0.5, 0.62, 0.5]));
    near.add(cup * 0.9, if plate { Part::Shade } else { Part::Ink });
    near.ink(len2(len2(x.abs() - 0.6, y - 0.42) - 0.25, z) - 0.065);
    near.accent(cube([x, y - 0.98 - 0.1 * (a * 3.0).sin(), z], 0.24, a));
}

pub(super) fn done(near: &mut Near, [x, y, z]: P3, a: f64) {
    let p = a / TAU;
    let end = 0.03 + 0.97 * ease(p / 0.4);
    let start = ease((p - 0.72) / 0.28) * 0.97;
    let (middle, half) = ((end + start) * PI, (end - start) * PI);
    let t = ((x.atan2(y) - middle) % TAU + TAU * 1.5) % TAU - PI;
    let near_t = t.clamp(-half, half);
    near.ink(if t.abs() < half {
        len2(len2(x, y) - 1.0, z) - 0.12
    } else {
        len3([x - (middle + near_t).sin(), y - (middle + near_t).cos(), z]) - 0.12
    });
    let flat = [x, y, 0.0];
    let low = [-0.12, -0.34, 0.0];
    let tick = rod(flat, [-0.46, 0.02, 0.0], low, 0.13).min(rod(flat, low, [0.5, 0.36, 0.0], 0.13));
    near.accent(slab(tick, z, 0.15) * 0.95);
}

/// A paper plane under way.
pub(super) fn ship(near: &mut Near, p: P3, a: f64) {
    const DART: [[f64; 2]; 4] = [[0.0, 1.15], [0.88, -0.72], [0.0, -0.32], [-0.88, -0.72]];
    let [x, y, z] = p;
    let flat = outline(x, y - 0.1, &DART);
    let fold = x.abs() < 0.035 && y < 0.55 && z > 0.0;
    let hull = flat.max(z.abs() - 0.03 - 0.3 * (-flat).clamp(0.0, 0.4)) * 0.85;
    near.add(hull, if fold { Part::Shade } else { Part::Ink });
    let l = 0.85 + 0.12 * (a * 9.0).sin() + 0.06 * (a * 23.0).sin();
    for side in [-0.3, 0.3] {
        near.accent(cone(p, [side, -0.52, 0.0], [side, -0.52 - l * 0.55, 0.0], 0.1, 0.02));
    }
    near.accent(cone(p, [0.0, -0.3, 0.0], [0.0, -0.35 - l, 0.0], 0.15, 0.02));
}

pub(super) fn puzzle(near: &mut Near, [x, y, z]: P3, a: f64) {
    let knob = |u: f64, v: f64| len2(x - u, y - v) - 0.17;
    let square = |u: f64, v: f64, h: f64| (x - u).abs().max((y - v).abs()) - h;
    let piece = |x: f64, y: f64| {
        let knob = |u: f64, v: f64| len2(x - u, y - v) - 0.17;
        let body = (x - 0.47).abs().max((y - 0.47).abs()) - 0.47;
        body.min(knob(-0.1, 0.5)).max(-knob(0.5, 0.1))
    };
    let low = square(-0.47, -0.47, 0.47).min(knob(-0.5, 0.1)).max(-knob(-0.1, -0.5));
    let cut = low.abs() < 0.05 || (y < 0.0 && x > 0.0 && x < 0.05);
    let board = square(0.0, 0.0, 0.94).max(-piece(x, y) + 0.03).max(z.abs() - 0.15);
    near.add(board * 0.8, if cut { Part::Shade } else { Part::Ink });
    let open = ease(0.5 + 0.8 * (a * 2.0).cos());
    let last = piece(x - open * 0.42, y - open * 0.42) + 0.02;
    near.accent(slab(last, z - open * 0.3, 0.15) * 0.85);
}

pub(super) fn focus(near: &mut Near, [x, y, z]: P3, a: f64) {
    for i in 0..5 {
        let i = f64::from(i);
        let s = 0.36 + i * 0.2;
        let (u, v) = turn(x, y, 0.16 * (a - i * 0.55).sin() + 0.05);
        let depth = z + 0.75 - i * 0.33 - 0.05 * (a * 3.0 - i * 1.1).sin();
        let edge = len2((u.abs() - s + 0.2).max(0.0), (v.abs() - s + 0.2).max(0.0)) - 0.2;
        near.ink(len2((edge.abs() - 0.032).max(0.0), (depth.abs() - 0.06).max(0.0)) - 0.015);
    }
    near.accent(cube([x, y, z + 0.7], 0.2, a));
}

/// Stairs that go up for as long as ez climbs them.
pub(super) fn stairs(near: &mut Near, [x, y, z]: P3, a: f64) {
    const STEPS: f64 = 18.0;
    const RISE: f64 = 0.115;
    const TURN: f64 = TAU / 9.0;
    let foot = -STEPS * RISE / 2.0;
    near.ink(drum([x, y, z], 0.13, STEPS * RISE / 2.0 + 0.1));
    let level = round((y - foot) / RISE);
    for i in [level - 1.0, level, level + 1.0] {
        if (0.0..STEPS).contains(&i) {
            let (u, v) = turn(x, z, -i * TURN);
            let tread = block_round([u - 0.5, y - foot - i * RISE, v], [0.42, 0.05, 0.19], 0.015);
            near.ink(tread * 0.9);
        }
    }
    let climbed = a / TAU * STEPS;
    let hop = ease((climbed - climbed.floor()) / 0.7);
    let h = climbed.floor() + hop;
    let (u, v) = turn(x, z, -h * TURN);
    let up = y - foot - h * RISE - 0.2 - 0.16 * (hop * PI).sin();
    near.accent(block([u - 0.62, up, v], [0.14, 0.14, 0.14]));
}
