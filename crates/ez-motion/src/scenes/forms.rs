//! Objects for their shape alone.

use std::f64::consts::{PI, TAU};

use super::shape::{
    Near, P3, Part, ball, block, block_round, cone, cube, drum, ease, edges, egg, len2, outline, rod, round, slab,
    slice, turn,
};

pub(super) fn wave(near: &mut Near, [x, y, z]: P3, a: f64) {
    const S: f64 = 0.3;
    let height = |i: f64, j: f64| 0.3 * (len2(i, j) * 1.15 - a * 3.0).sin();
    let (column, row) = ((x / S).floor(), (z / S).floor());
    for i in [column, column + 1.0] {
        for j in [row, row + 1.0] {
            let (i, j) = (i.clamp(-3.0, 3.0), j.clamp(-3.0, 3.0));
            let h = height(i, j);
            let post = [x - i * S, y - h / 2.0 + 0.3, z - j * S];
            near.ink(block_round(post, [0.125, 0.3 + h / 2.0, 0.125], 0.015) * 0.9);
        }
    }
    near.accent(cube([x, y - height(0.0, 0.0).max(0.1) - 0.42, z], 0.17, a));
}

pub(super) fn gyro(near: &mut Near, [x, y, z]: P3, a: f64) {
    let mut p = [x, y, z];
    for (radius, thick, speed) in [(1.06, 0.085, 1.0), (0.8, 0.075, -2.0), (0.55, 0.065, 3.0)] {
        let (u, v) = turn(p[1], p[2], a * speed + 0.9);
        let (q, w) = turn(p[0], u, 0.9);
        p = [q, w, v];
        let band = ((len2(q, v) - radius).abs() - thick * 0.62).max(w.abs() - thick * 1.35);
        near.ink(band * 0.95);
    }
    near.accent(cube([x, y, z], 0.2, a * 2.0));
}

pub(super) fn burst(near: &mut Near, p: P3, a: f64) {
    let s = 0.35 + 0.27 * ease(0.5 - 0.62 * (a * 2.0).cos());
    let place = p.map(|n| round(n / s).clamp(-1.0, 1.0));
    if place == [0.0; 3] {
        // The pieces around the middle are still this near.
        near.ink(0.1);
    } else {
        let own = [p[0] - place[0] * s, p[1] - place[1] * s, p[2] - place[2] * s];
        near.ink(block(own, [0.155; 3]));
    }
    near.accent(cube(p, (s * 0.62 - 0.04).min(0.3), 0.0));
}

pub(super) fn sponge(near: &mut Near, [x, y, z]: P3, a: f64) {
    const HALF: f64 = 0.82;
    let mut body = block_round([x, y, z], [HALF; 3], 0.0);
    let mut scale = 1.0 / HALF;
    for _ in 0..2 {
        let hole = |v: f64| {
            let u = v * scale + 1.0;
            (1.0 - 3.0 * (u - 2.0 * (u / 2.0).floor() - 1.0).abs()).abs()
        };
        let (p, q, r) = (hole(x), hole(y), hole(z));
        scale *= 3.0;
        body = body.max((p.max(q).min(q.max(r)).min(r.max(p)) - 1.0) / scale);
    }
    near.ink(body);
    near.accent(cube([x, y - 0.84 - 0.24 * (a * 2.0).sin(), z], 0.235, a));
}

pub(super) fn tesseract(near: &mut Near, p: P3, a: f64) {
    let inner = 0.36 + 0.05 * (a * 3.0).sin();
    near.ink(edges(p, 0.86, 0.058));
    near.ink(edges(p, inner + 0.05, 0.042));
    near.ink(rod(p.map(f64::abs), [inner; 3], [0.8; 3], 0.05));
    near.accent(cube(p, 0.19, a * 2.0));
}

pub(super) fn mobius(near: &mut Near, [x, y, z]: P3, a: f64) {
    let r = len2(x, z);
    let (u, v) = turn(r - 0.84, y, z.atan2(x) / 2.0);
    near.ink((len2((u.abs() - 0.36).max(0.0), (v.abs() - 0.03).max(0.0)) - 0.03) * 0.8);
    let at = a * 2.0;
    let (s, c) = at.sin_cos();
    let along = (z * c - x * s).atan2(x * c + z * s);
    let (p, q) = turn(r - 0.84, y, at / 2.0);
    near.accent(block([p, q - 0.24, along * 0.84], [0.16; 3]) * 0.8);
}

pub(super) fn helix(near: &mut Near, p: P3, a: f64) {
    const K: f64 = 3.1;
    const N: f64 = 0.25;
    let [x, y, z] = p;
    let (s, c) = (y.clamp(-1.25, 1.25) * K).sin_cos();
    for g in [0.52, -0.52] {
        near.ink((len2(x - g * c, z - g * s) * 0.62 - 0.075).max(y.abs() - 1.25));
    }
    let rung = round(y / N).clamp(-4.0, 4.0);
    let h = rung * N;
    let (q, r) = ((h * K).cos() * 0.5, (h * K).sin() * 0.5);
    let lit = rung == (a / TAU * 9.0).floor() % 9.0 - 4.0;
    let part = if lit { Part::Accent } else { Part::Ink };
    near.add(rod(p, [-q, h, -r], [q, h, r], 0.05), part);
}

pub(super) fn gem(near: &mut Near, [x, y, z]: P3, _: f64) {
    let facet = |late: f64| {
        let s = TAU / 8.0;
        let a = z.atan2(x) + late * s;
        len2(x, z) * (a - round(a / s) * s).cos()
    };
    let (q, p) = (facet(0.0), facet(0.5));
    let top = y - 0.42;
    let crown = (q * 0.64 + y * 0.77 - 0.72).max(p * 0.5 + y * 0.866 - 0.66);
    let under = (q * 0.72 - y * 0.69 - 0.62).max(p * 0.66 - y * 0.75 - 0.66);
    let part = if top > -0.012 { Part::Accent } else { Part::Ink };
    near.add(top.max(crown).max(under).max(q - 0.92), part);
}

pub(super) fn knot(near: &mut Near, [x, y, z]: P3, a: f64) {
    let t = z.atan2(x);
    let r = len2(x, z) - 0.68;
    let (s, c) = (t * 1.5).sin_cos();
    let (u, v) = (r * c + y * s, -r * s + y * c);
    let round_two = if u > 0.0 { 0.0 } else { 1.0 };
    let along = (t / TAU + round_two + 3.0 - a / TAU * 2.0) % 2.0;
    let part = if along < 0.42 { Part::Accent } else { Part::Ink };
    near.add((len2(u.abs() - 0.27, v) - 0.155) * 0.62, part);
}

pub(super) fn planet(near: &mut Near, [x, y, z]: P3, _: f64) {
    const CRATERS: [[f64; 4]; 7] = [
        [0.5, 0.3, 0.35, 0.2],
        [-0.4, 0.42, 0.4, 0.16],
        [-0.3, -0.2, 0.6, 0.22],
        [0.35, -0.42, -0.45, 0.22],
        [-0.5, 0.1, -0.5, 0.24],
        [0.1, 0.3, -0.62, 0.17],
        [0.62, -0.15, 0.1, 0.14],
    ];
    let body = CRATERS.into_iter().fold(ball([x, y, z], 0.66), |body, [u, v, w, r]| {
        body.max(r - 0.03 - ball([x - u, y - v, z - w], 0.0))
    });
    near.ink(body);
    let ring = len2(x, z) - 1.03;
    near.accent(len2((ring.abs() - 0.15).max(0.0), (y.abs() - 0.015).max(0.0)) - 0.02);
}

pub(super) fn rocket(near: &mut Near, p: P3, a: f64) {
    const FIN: [[f64; 2]; 4] = [[0.2, -0.2], [0.62, -0.62], [0.62, -0.98], [0.2, -0.7]];
    let [x, y, z] = p;
    near.ink(egg([x, y - 0.05, z], [0.37, 1.02, 0.37]).max(-0.66 - y));
    let frame = (ball([x, y - 0.32, z - 0.33], 0.0) - 0.17).abs() - 0.035;
    near.ink(frame.max(-0.05 + (z - 0.33).abs() - 0.1));
    near.shade(ball([x, y - 0.32, z - 0.25], 0.15));
    let (r, s, _) = slice(x, z, 3.0);
    near.ink(slab(outline(r, y, &FIN), s, 0.05));
    near.shade(drum([x, y + 0.7, z], 0.2, 0.08));
    let tip = [0.03 * (a * 11.0).sin(), -1.22 + 0.09 * (a * 17.0).sin(), 0.0];
    near.accent(cone(p, [0.0, -0.86, 0.0], tip, 0.17, 0.03));
}

/// A puzzle cube, turned one layer at a time.
pub(super) fn twist(near: &mut Near, [x, y, z]: P3, a: f64) {
    const S: f64 = 0.39;
    let t = a / TAU * 4.0;
    let quarter = (t.floor() + ease((t - t.floor()) / 0.7)) * PI / 2.0;
    let j = round(y / S).clamp(-1.0, 1.0);
    let (u, w) = turn(x, z, quarter * j);
    let (i, k) = (round(u / S).clamp(-1.0, 1.0), round(w / S).clamp(-1.0, 1.0));
    let corner = i == 1.0 && j == 1.0 && k == 1.0;
    let piece = block_round([u - i * S, y - j * S, w - k * S], [0.182, 0.182, 0.182], 0.03);
    near.add(piece * 0.82, if corner { Part::Accent } else { Part::Ink });
    // Rays slow down between two layers, where the turned one starts.
    if (y - 0.5 * S * if y > 0.0 { 1.0 } else { -1.0 }).abs() < 0.04 {
        near.far = near.far.min(0.03);
    }
}
