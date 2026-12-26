//! Objects of the work itself. ez stays put in the middle and the work moves around it.

use std::f64::consts::{PI, TAU};

use super::shape::{Near, P3, Part, ball, block, block_round, cone, cube, ease, egg, hash, outline, rod, round, slab};

const CHEVRON: [[f64; 2]; 6] = [
    [-1.05, 0.82],
    [-0.62, 0.82],
    [0.16, 0.0],
    [-0.62, -0.82],
    [-1.05, -0.82],
    [-0.27, 0.0],
];
const BRACE: [P3; 6] = [
    [-0.52, 0.98, 0.0],
    [-0.7, 0.94, 0.0],
    [-0.79, 0.8, 0.0],
    [-0.79, 0.3, 0.0],
    [-0.86, 0.1, 0.0],
    [-1.04, 0.0, 0.0],
];

pub(super) fn prompt(near: &mut Near, [x, y, z]: P3, a: f64) {
    near.ink(slab(outline(x, y, &CHEVRON), z, 0.2) * 0.95);
    let h = 0.1 + 0.68 * ease(0.5 + 1.6 * (a * 4.0).sin());
    near.accent(block([x - 0.72, y + 0.8 - h, z], [0.3, h, 0.2]));
}

pub(super) fn keys(near: &mut Near, [x, y, z]: P3, a: f64) {
    const SIDE: f64 = 0.62;
    let p = a / TAU;
    near.shade(block_round([x, y + 0.3, z], [1.6, 0.1, 0.98], 0.06));
    let (column, row) = ((x / SIDE).floor(), (z / SIDE).floor());
    for i in [column, column + 1.0] {
        for j in [row, row + 1.0] {
            let (i, j) = (i.clamp(-2.0, 2.0), j.clamp(-1.0, 1.0));
            let ez = i == 0.0 && j == 0.0;
            let (beat, late, lift) = if ez {
                (4.0, 0.1, 0.14)
            } else {
                (2.0, hash(i + 7.0, j + 3.0), 0.0)
            };
            let when = (p * beat + late) % 1.0;
            let down = 0.2 * ease(1.0 - (when - 0.5).abs() * 9.0);
            let up = y - lift + down;
            let k = 1.0 + 0.7 * (up + 0.1);
            let cap = block_round([(x - i * SIDE) * k, up, (z - j * SIDE) * k], [0.25, 0.22, 0.235], 0.04);
            near.add(cap * 0.65, if ez { Part::Accent } else { Part::Ink });
        }
    }
}

pub(super) fn braces(near: &mut Near, [x, y, z]: P3, a: f64) {
    let p = [-x.abs(), y.abs(), 0.0];
    let flat = BRACE
        .windows(2)
        .fold(9.0_f64, |flat, ends| flat.min(rod(p, ends[0], ends[1], 0.125)));
    near.ink(slab(flat, z, 0.17) * 0.95);
    near.accent(cube([x, y - 0.07 * (a * 3.0).sin(), z], 0.27, a));
}

pub(super) fn branch(near: &mut Near, p: P3, a: f64) {
    const LINES: [(P3, P3); 6] = [
        ([-1.35, -0.1, 0.0], [1.35, -0.1, 0.0]),
        ([-0.95, -0.1, 0.0], [-0.5, 0.62, 0.0]),
        ([-0.5, 0.62, 0.0], [0.45, 0.62, 0.0]),
        ([0.45, 0.62, 0.0], [0.9, -0.1, 0.0]),
        ([-0.35, -0.1, 0.0], [0.0, -0.7, 0.0]),
        ([0.0, -0.7, 0.0], [0.85, -0.7, 0.0]),
    ];
    const COMMITS: [[f64; 2]; 8] = [
        [-0.95, -0.1],
        [-0.35, -0.1],
        [0.28, -0.1],
        [0.9, -0.1],
        [-0.4, 0.62],
        [0.35, 0.62],
        [0.1, -0.7],
        [0.85, -0.7],
    ];
    const WAY: [[f64; 2]; 5] = [[-0.95, -0.1], [-0.5, 0.62], [0.45, 0.62], [0.9, -0.1], [1.35, -0.1]];
    let [x, y, z] = p;
    for (from, to) in LINES {
        near.ink(rod(p, from, to, 0.08));
    }
    for [i, j] in COMMITS {
        near.ink(ball([x - i, y - j, z], 0.18));
    }
    let t = (ease(0.5 - 0.56 * a.cos()) * 4.0).min(3.999);
    let (from, to, f) = (WAY[t as usize], WAY[t as usize + 1], t - t.floor());
    let at = |side: usize| from[side] + (to[side] - from[side]) * f;
    near.accent(cube([x - at(0), y - at(1), z], 0.23, a * 2.0));
}

pub(super) fn windows(near: &mut Near, [x, y, z]: P3, a: f64) {
    let typed = a / TAU * 4.6;
    for (back, k) in [(false, 0.0), (true, 1.0)] {
        let x = x + 0.3 - k * 0.62;
        let y = y + 0.28 - k * 0.56 - 0.03 * (a * 2.0 + k * 2.0).sin();
        let z = z - 0.35 + k * 0.75;
        // Far from a window its outside is all that counts.
        if (x.abs() - 1.05).max(y.abs() - 0.74).max(z.abs() - 0.12) > 0.3 {
            near.ink(block([x, y, z], [1.03, 0.7, 0.1]));
            continue;
        }
        let glass = z > 0.03 && x.abs() < 0.88 && y < 0.4 && y > -0.55;
        let part = if glass { Part::Shade } else { Part::Ink };
        near.add(block_round([x, y, z], [1.0, 0.66, 0.06], 0.03), part);
        let shift = usize::from(back);
        for i in 0..3 {
            let line = i as f64;
            let full = [0.8, 1.1, 0.6][(i + shift) % 3];
            let left = -0.74 + [0.0, 0.22, 0.22][(i + shift) % 3];
            let long = if back {
                full
            } else {
                full * (typed - line).clamp(0.0, 1.0)
            };
            let y = y - 0.2 + line * 0.29;
            if long > 0.03 {
                let middle = [x - left - long / 2.0, y, z - 0.09];
                near.ink(block_round(middle, [long / 2.0, 0.075, 0.04], 0.01));
            }
            if !back && line == typed.floor().clamp(0.0, 2.0) {
                let cursor = [x - left - long - 0.14, y, z - 0.1];
                near.accent(block_round(cursor, [0.11, 0.125, 0.06], 0.01));
            }
        }
    }
}

pub(super) fn chip(near: &mut Near, [x, y, z]: P3, a: f64) {
    let pins = |u: f64, w: f64| {
        let w = w - 0.3 * round(w / 0.3).clamp(-2.0, 2.0);
        block_round([u.abs() - 0.97, y + 0.06, w], [0.25, 0.05, 0.085], 0.01)
    };
    near.ink(pins(x, z).min(pins(z, x)));
    let side = x.abs().max(z.abs());
    let groove = y > 0.1 && side < 0.62 && side > 0.5;
    let part = if groove { Part::Shade } else { Part::Ink };
    near.add(block_round([x, y, z], [0.82, 0.13, 0.82], 0.04), part);
    let h = 0.1 + 0.07 * (a * 4.0).sin();
    near.accent(block_round([x, y - 0.12 - h, z], [0.37, h, 0.37], 0.03));
}

pub(super) fn bug(near: &mut Near, [x, y, z]: P3, a: f64) {
    let side = x.abs();
    let stripe = side < 0.045 || z > 0.3;
    let shell = egg([x, y, z + 0.22], [0.6, 0.36, 0.74]).max(-0.14 - y) * 0.9;
    near.add(shell, if stripe { Part::Shade } else { Part::Ink });
    near.ink(egg([x, y + 0.02, z - 0.62], [0.37, 0.24, 0.25]));
    near.shade(ball([side - 0.22, y - 0.12, z - 0.76], 0.09));
    let p = [side, y, z];
    for (i, foot) in [(0.0, 0.42), (1.0, -0.3), (2.0, -0.3)] {
        let t = a * 6.0 + i * PI + if x > 0.0 { 0.0 } else { PI };
        let forth = (1.0 - i) * 0.5 - 0.14 + 0.08 * t.sin();
        let up = 0.08 * t.cos().max(0.0);
        let knee = [0.9, 0.08 + up, forth + (1.0 - i) * 0.12];
        near.ink(rod(p, [0.4, 0.0, (1.0 - i) * 0.4 - 0.14], knee, 0.065));
        near.ink(cone(p, knee, [1.12, -0.25 + up, forth + foot], 0.06, 0.045));
    }
    near.ink(rod(p, [0.13, 0.08, 0.8], [0.42, 0.2, 1.2], 0.045));
    let hop = 0.05 * (a * 6.0).sin().abs();
    near.accent(cube([x, y - 0.42 - hop, z + 0.24], 0.17, a));
}

pub(super) fn chevron(near: &mut Near, [x, y, z]: P3, a: f64) {
    const OUTLINE: [[f64; 2]; 6] = [
        [-0.78, 1.12],
        [-0.2, 1.12],
        [0.92, 0.0],
        [-0.2, -1.12],
        [-0.78, -1.12],
        [0.34, 0.0],
    ];
    let p = a / TAU * 3.0 % 1.0;
    let band = 1.25 - p * 1.7;
    let lit = (y.abs() - band).abs() < 0.13;
    let part = if lit { Part::Accent } else { Part::Ink };
    near.add(slab(outline(x + 0.1, y, &OUTLINE), z, 0.24) * 0.95, part);
}

/// The first computer.
pub(super) fn computer(near: &mut Near, p: P3, a: f64) {
    let [x, y, z] = p;
    let case = block_round([x, y - 0.24, z], [0.76, 0.6, 0.5], 0.08);
    near.ink(case.max(-block_round([x, y - 0.28, z - 0.5], [0.6, 0.42, 0.1], 0.04)));
    near.shade(block([x, y - 0.28, z - 0.38], [0.61, 0.43, 0.03]));
    near.ink(block_round([x, y + 0.52, z], [0.84, 0.17, 0.56], 0.04));
    near.shade(block([x - 0.4, y + 0.5, z - 0.56], [0.26, 0.025, 0.03]));
    let tip = [-0.2, 0.29, 0.43];
    near.accent(rod(p, [-0.42, 0.5, 0.43], tip, 0.065));
    near.accent(rod(p, tip, [-0.42, 0.08, 0.43], 0.065));
    if (a * 6.0).sin() > -0.3 {
        near.accent(block([x - 0.13, y - 0.07, z - 0.43], [0.19, 0.06, 0.05]));
    }
}

/// Turns a small ez on its own, to stand in the middle of a scene.
pub(super) fn ez(near: &mut Near, p: P3, _: f64) {
    near.accent(cube(p, 0.43, 0.0));
}
