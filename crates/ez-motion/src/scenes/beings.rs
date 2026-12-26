//! Objects that are alive, or were.

use super::shape::{Near, P3, Part, ball, block, block_round, cone, egg, len2, melt, rod, slice};

pub(super) fn astronaut(near: &mut Near, [x, y, z]: P3, a: f64) {
    let (side, y) = (x.abs(), y - 0.02 * (a * 2.0).sin());
    let opening = egg([x, y - 0.28, z - 0.5], [0.53, 0.42, 0.42]);
    near.ink(ball([x, y - 0.28, z], 0.66).max(-opening));
    let glint = (x + 0.26) * (x + 0.26) * 3.2 + (y - 0.42) * (y - 0.42) * 9.0 < 0.11 + 0.05 * a.sin() && z > 0.0;
    let part = if glint { Part::Accent } else { Part::Shade };
    near.add(egg([x, y - 0.28, z - 0.13], [0.52, 0.43, 0.47]), part);
    near.ink(len2(len2(x, z) - 0.4, y + 0.36) - 0.1);
    let body = egg([x, y + 0.84, z], [0.62, 0.52, 0.44]);
    near.ink(melt(body, ball([side - 0.62, y + 0.72, z], 0.26), 0.2));
    near.ink(cone([side, y, z], [0.64, -0.74, 0.0], [0.8, -1.2, 0.14], 0.2, 0.18));
    near.ink(block_round([x, y + 0.6, z + 0.46], [0.46, 0.52, 0.2], 0.1));
    near.shade(block_round([x, y + 0.86, z - 0.42], [0.24, 0.15, 0.08], 0.03));
    near.ink(len2(len2(side - 0.66, y - 0.28), (z.abs() - 0.1).max(0.0)) - 0.13);
}

pub(super) fn skull(near: &mut Near, [x, y, z]: P3, _: f64) {
    let side = x.abs();
    let p = [side, y, z];
    let crown = egg([x, y - 0.3, z + 0.14], [0.72, 0.64, 0.82]);
    let head = melt(crown, egg([x, y - 0.1, z - 0.34], [0.56, 0.42, 0.4]), 0.22);
    let head = melt(head, egg([side - 0.4, y + 0.2, z - 0.36], [0.2, 0.13, 0.26]), 0.16);
    let head = melt(head, egg([x, y + 0.42, z - 0.4], [0.33, 0.3, 0.32]), 0.2);
    let head = melt(head, rod(p, [0.13, 0.17, 0.74], [0.42, 0.13, 0.6], 0.075), 0.09);
    let eye = egg([side - 0.275, y + 0.02, z - 0.74], [0.19, 0.17, 0.34]);
    let nose = egg([side - 0.045, y + 0.3, z - 0.76], [0.08, 0.17, 0.24]);
    let chin = egg([x, y + 0.76, z - 0.34], [0.34, 0.19, 0.36]);
    let jaw = melt(chin, rod(p, [0.4, -0.28, 0.0], [0.27, -0.76, 0.3], 0.085), 0.12);
    let upper = egg([x, y + 0.52, z - 0.4], [0.31, 0.17, 0.33]);
    let lower = egg([x, y + 0.7, z - 0.38], [0.29, 0.14, 0.32]);
    let jaw = melt(jaw, upper.min(lower), 0.05);
    let teeth = y < -0.44
        && y > -0.8
        && z > 0.3
        && side < 0.3
        && ((x.atan2(z - 0.1) * 6.6).cos().abs() < 0.3 || (y + 0.62).abs() < 0.03);
    let dark = teeth || eye.min(nose) < 0.03;
    let bone = -melt(-head.min(jaw), eye.min(nose), 0.05);
    near.add(bone * 0.85, if dark { Part::Shade } else { Part::Ink });
    near.accent(ball([side - 0.275, y + 0.02, z - 0.55], 0.095));
}

pub(super) fn jelly(near: &mut Near, [x, y, z]: P3, a: f64) {
    let pulse = 0.05 * (a * 4.0).sin();
    let (up, k) = (y - 0.3 - pulse, 1.0 - pulse * 1.2);
    let rim = -0.08 - up - 0.06 * (z.atan2(x) * 8.0).cos();
    let bell = egg([x, up, z], [0.8 * k, 0.68, 0.8 * k]);
    let inside = egg([x, up + 0.12, z], [0.72 * k, 0.58, 0.72 * k]);
    near.ink(bell.max(-inside).max(rim) * 0.85);
    if y < 0.3 {
        let (u, v, i) = slice(x, z, 8.0);
        let q = (0.25 - y).clamp(0.0, 1.35);
        let swing = 0.09 * (q * 5.0 - a * 4.0 + i * 2.1).sin() * q;
        let arm = len2(u - 0.62 * k + q * 0.12, v - swing) - 0.05 + q * 0.02;
        near.ink(arm.max(y - 0.3).max(-1.1 - y - 0.12 * (i * 5.0).sin()) * 0.8);
    }
    let c = (0.3 - y).clamp(0.0, 0.95);
    let (m, n, _) = slice(x, z, 3.0);
    let across = m - 0.13 - 0.05 * (c * 9.0 - a * 4.0).sin();
    let along = n - 0.06 * (c * 7.0 - a * 4.0 + 1.0).sin();
    let heart = len2(across, along) - 0.09 + c * 0.05;
    near.accent(heart.max(y - 0.35).max(-0.75 - y) * 0.75);
}

pub(super) fn crab(near: &mut Near, [x, y, z]: P3, a: f64) {
    let side = x.abs();
    let p = [side, y, z];
    let claw_y = y - if x > 0.0 { 0.05 * (a * 3.0).sin() } else { 0.0 };
    near.ink(egg([x, y + 0.05, z], [0.66, 0.38, 0.44]));
    near.ink(rod(p, [0.2, 0.2, 0.24], [0.22, 0.5, 0.3], 0.055));
    near.ink(ball([side - 0.22, y - 0.54, z - 0.32], 0.13));
    near.shade(ball([side - 0.22, y - 0.55, z - 0.43], 0.07));
    near.ink(rod([side, claw_y, z], [0.5, 0.0, 0.2], [0.92, 0.2, 0.3], 0.09));
    let (nx, ny) = (side - 0.96, claw_y - 0.5);
    let claw = egg([nx, ny, z - 0.32], [0.27, 0.34, 0.17]);
    near.ink(claw.max(-(nx.abs() - ny * 0.55) * 0.87));
    for k in [-0.26, 0.0, 0.26] {
        let knee = [0.86, -0.1, k * 1.5];
        near.ink(rod(p, [0.45, -0.12, k], knee, 0.055));
        near.ink(cone(p, knee, [1.0, -0.5, k * 1.7], 0.055, 0.03));
    }
    near.accent(block([x - 0.96, claw_y - 0.84, z - 0.32], [0.16; 3]));
}

pub(super) fn cat(near: &mut Near, p: P3, a: f64) {
    let [x, y, z] = p;
    let side = x.abs();
    let mirrored = [side, y, z];
    let body = cone(p, [0.0, -0.62, -0.1], [0.0, -0.05, 0.02], 0.42, 0.27);
    let paw = rod(mirrored, [0.15, -0.2, 0.2], [0.15, -0.9, 0.32], 0.11);
    let haunch = egg([side - 0.32, y + 0.78, z - 0.08], [0.2, 0.22, 0.34]);
    let head = egg([x, y - 0.4, z - 0.12], [0.45, 0.37, 0.36]);
    let ear = cone(mirrored, [0.25, 0.62, 0.1], [0.36, 0.98, 0.06], 0.17, 0.02);
    near.ink(melt(melt(body, paw.min(haunch), 0.12), head.min(ear), 0.06));
    let wag = 0.12 * (a * 2.0).sin();
    let (low, high) = ([0.78, -0.8, -0.25], [0.92 + wag * 0.5, -0.35, -0.25]);
    near.ink(rod(p, [0.3, -0.88, -0.3], low, 0.1));
    near.ink(rod(p, low, high, 0.1));
    near.ink(cone(p, high, [0.76 + wag, 0.02, -0.25], 0.1, 0.07));
    let open = if (a * 4.0).sin() > 0.97 { 0.02 } else { 0.095 };
    near.accent(egg([side - 0.18, y - 0.45, z - 0.43], [0.1, open, 0.07]));
    near.shade(egg([x, y - 0.3, z - 0.5], [0.06, 0.045, 0.05]));
}
