//! Objects of the crew: who works, and how they stay in touch.

use std::f64::consts::TAU;

use super::shape::{
    Near, P3, Part, ball, block, block_round, cone, cube, drum, drum_round, ease, egg, len2, len3, melt, outline, rod,
    round, slice, turn,
};

pub(super) fn crew(near: &mut Near, [x, y, z]: P3, a: f64) {
    let bob = |late: f64| (a * 4.0 + late).sin();
    member(
        near,
        [x + 0.72, y - 0.16 - 0.04 * bob(0.0), z + 0.35],
        1.0,
        Part::Ink,
        a,
    );
    member(
        near,
        [x - 0.72, y - 0.16 - 0.04 * bob(2.0), z + 0.35],
        1.0,
        Part::Ink,
        a,
    );
    member(near, [x, y + 0.24 - 0.05 * bob(4.0), z - 0.4], 0.86, Part::Accent, a);
}

fn member(near: &mut Near, p: P3, size: f64, part: Part, a: f64) {
    let p = p.map(|n| n / size);
    let [x, y, z] = p;
    let mut put = |far: f64, part: Part| near.add(far * size * 0.95, part);
    let look = 0.06 * (a * 2.0 + size * 9.0).sin();
    let visor = z > 0.2 && (x - look).abs() < 0.3 && (y - 0.3).abs() < 0.17;
    let head = block_round([x, y - 0.3, z], [0.4, 0.31, 0.34], 0.13);
    put(head, if visor { Part::Shade } else { part });
    let eye = [(x - look).abs() - 0.13, y - 0.3, z - 0.35];
    put(egg(eye, [0.062, 0.1, 0.05]), Part::Ink);
    put(block_round([x, y + 0.34, z], [0.29, 0.26, 0.22], 0.12), part);
    put(rod([x.abs(), y, z], [0.34, -0.2, 0.0], [0.44, -0.5, 0.06], 0.075), part);
    put(rod(p, [0.0, 0.6, 0.0], [0.0, 0.78, 0.0], 0.035), part);
    put(ball([x, y - 0.82, z], 0.075), part);
}

pub(super) fn robot(near: &mut Near, [x, y, z]: P3, a: f64) {
    let (side, y) = (x.abs(), y - 0.02 * (a * 2.0).sin());
    let blink = 1.0 - ((a / TAU * 3.0 % 1.0) - 0.5).abs() * 26.0;
    let open = 0.16 * (1.0 - 0.9 * blink.max(0.0)) + 0.012;
    let visor = z > 0.35 && block_round([x, y - 0.3, 0.0], [0.6, 0.36, 1.0], 0.16) < 0.0;
    let head = block_round([x, y - 0.3, z], [0.78, 0.56, 0.56], 0.2);
    near.add(head, if visor { Part::Shade } else { Part::Ink });
    near.accent(egg([side - 0.27, y - 0.32, z - 0.55], [0.13, open, 0.1]));
    near.ink(block_round([x, y - 0.1 + 0.02, z - 0.56], [0.16, 0.03, 0.04], 0.01));
    let ear = len2((len2(y - 0.3, z) - 0.2).max(0.0), ((side - 0.84).abs() - 0.07).max(0.0));
    near.ink(ear - 0.03);
    near.ink(rod([x, y, z], [0.0, 0.85, 0.0], [0.0, 1.12, 0.0], 0.045));
    near.ink(ball([x, y - 1.2, z], 0.12));
    near.ink(drum([x, y + 0.33, z], 0.2, 0.12));
    near.ink(block_round([x, y + 0.72, z], [0.6, 0.3, 0.36], 0.18));
    near.ink(rod([side, y, z], [0.66, -0.6, 0.0], [0.86, -0.98, 0.1], 0.13));
    near.shade(block_round([x, y + 0.7, z - 0.35], [0.2, 0.1, 0.04], 0.01));
}

/// An arm that lifts ez from one stack to the other.
pub(super) fn builder(near: &mut Near, p: P3, a: f64) {
    const SHOULDER: f64 = -0.5;
    let [x, y, z] = p;
    let t = ease(0.5 + 0.75 * (a * 2.0).cos()) * 2.0 - 1.0;
    let held_x = t * 0.85;
    let held_y = -0.52 + (1.0 - t * t) * 0.62 + if t > 0.0 { 0.19 * t } else { 0.0 };
    let hand_y = held_y + 0.42;
    let reach = len2(held_x, hand_y - SHOULDER).min(1.46);
    let way = (hand_y - SHOULDER).atan2(held_x);
    let bend = (reach / 1.5).clamp(-1.0, 1.0).acos() * if held_x < 0.0 { -1.0 } else { 1.0 };
    let elbow = [(way + bend).cos() * 0.75, SHOULDER + (way + bend).sin() * 0.75, 0.0];
    let hand = [held_x, hand_y, 0.0];
    let shoulder = [0.0, SHOULDER, 0.0];
    near.ink(drum_round([x, y + 0.85, z], 0.36, 0.1, 0.03));
    near.ink(rod(p, [0.0, -0.8, 0.0], shoulder, 0.17));
    near.ink(cone(p, shoulder, elbow, 0.12, 0.1));
    near.ink(cone(p, elbow, hand, 0.1, 0.08));
    let joint = len2(x - elbow[0], y - elbow[1]) - 0.13;
    near.ink(len2(joint.max(0.0), (z.abs() - 0.13).max(0.0)) - 0.03);
    near.ink(block([x - held_x, y - hand_y + 0.09, z], [0.25, 0.045, 0.12]));
    let finger = [(x - held_x).abs() - 0.235, y - hand_y + 0.23, z];
    near.ink(block_round(finger, [0.03, 0.16, 0.1], 0.01));
    near.ink(block([x + 0.85, y + 0.85, z], [0.25, 0.1, 0.25]));
    let gap = (y + 0.755).abs() < 0.02;
    let stack = block([x - 0.85, y + 0.755, z], [0.25, 0.195, 0.25]);
    near.add(stack, if gap { Part::Shade } else { Part::Ink });
    near.accent(cube([x - held_x, y - held_y, z], 0.195, 0.0));
}

pub(super) fn channel(near: &mut Near, [x, y, z]: P3, a: f64) {
    let (u, v, i) = slice(x, z, 6.0);
    let p = (a / TAU * 6.0 + (i + 6.0) * 0.37) % 1.0;
    let (h, k) = if i % 2.0 == 0.0 { (-0.3, 1.0 - p) } else { (0.3, p) };
    near.ink(rod([u, y, v], [0.2, 0.0, 0.0], [1.05, h, 0.0], 0.042) * 0.95);
    near.ink(ball([u - 1.1, y - h, v], 0.2) * 0.95);
    near.ink(ball([u - 0.3 - 0.65 * k, y - h * (0.12 + 0.76 * k), v], 0.095) * 0.95);
    near.accent(cube([x, y, z], 0.27, -a * 2.0));
}

/// Plan, build, check, and again.
pub(super) fn turns(near: &mut Near, [x, y, z]: P3, a: f64) {
    const ARROW: [[f64; 2]; 7] = [
        [-0.78, 0.12],
        [0.2, 0.12],
        [0.2, 0.3],
        [0.74, 0.0],
        [0.2, -0.3],
        [0.2, -0.12],
        [-0.78, -0.12],
    ];
    const THIRD: f64 = TAU / 3.0;
    let (u, w) = turn(x, z, a * 2.0);
    let t = w.atan2(u);
    for other in [-1.0, 0.0, 1.0] {
        let along = t - (round(t / THIRD) + other) * THIRD;
        let arrow = outline(along * 0.95, len2(u, w) - 0.95, &ARROW).max(y.abs() - 0.13);
        near.ink(arrow * 0.8);
    }
    near.accent(cube([x, y - 0.05 - 0.06 * (a * 3.0).sin(), z], 0.28, a));
}

pub(super) fn brain(near: &mut Near, p: P3, a: f64) {
    let [x, y, z] = p;
    let side = x.abs();
    let along = (z * 7.5 + 2.2 * (y * 5.0 + 1.0).sin() + side * 2.0).sin() * 0.6;
    let folds = along + (y * 8.0 + 2.0 * (z * 4.5).sin() - side * 3.0).sin() * 0.4;
    let upper = egg([side - 0.33, y - 0.12, z], [0.44, 0.62, 0.92]);
    let lower = egg([side - 0.4, y + 0.22, z - 0.15], [0.36, 0.34, 0.55]);
    let thought = len3([side - 0.5, y - 0.3 - 0.22 * (a * 2.0).sin(), z - 0.55 * a.cos()]);
    let part = if thought < 0.4 {
        Part::Accent
    } else if folds < -0.42 {
        Part::Shade
    } else {
        Part::Ink
    };
    near.add((melt(upper, lower, 0.15) - 0.05 * folds).max(0.025 - side) * 0.62, part);
    near.shade(egg([side - 0.2, y + 0.46, z + 0.62], [0.3, 0.2, 0.3]) - 0.02 * (y * 40.0).sin());
    near.ink(cone(p, [0.0, -0.3, -0.25], [0.0, -0.86, -0.4], 0.15, 0.11));
}
