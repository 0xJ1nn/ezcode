//! Scenes out in space.

use std::f64::consts::TAU;

use super::canvas::{stamp, stamp_ez};
use super::picture::cell;
use super::shape::{Part, cross, dot, ease, hash, len2, len3, noise, round, step, unit};
use super::view::Spot;
use crate::loader::Frame;

/// A black hole. Light bends here, so the rays do too: the far side of the disk shows above and below the hole.
pub(super) fn hole(a: f64) -> Box<dyn Fn(f64, f64) -> Option<Spot> + Sync> {
    let phase = a / TAU;
    let (sp, cp) = (0.113 + 0.03 * a.sin()).sin_cos();
    let (sr, cr) = (-0.2_f64).sin_cos();
    Box::new(move |u, v| {
        let (px, py) = (u * cr - v * sr, u * sr + v * cr);
        let len = len3([px, py, 1.95]);
        let (up, ahead) = (py / len, 1.95 / len);
        let mut at = [0.0, 1.15, -10.0];
        let mut way = [px / len, up * cp - ahead * sp, up * sp + ahead * cp];
        let spin = cross(at, way);
        let pull = dot(spin, spin);
        let (mut light, mut left, mut near, mut fell) = (0.0, 1.0, 99.0_f64, false);
        for _ in 0..220 {
            let r = len3(at);
            near = near.min(r);
            fell = r < 1.0;
            if fell || r > 13.0 {
                break;
            }
            let dt = (0.085 * (r - 0.7)).clamp(0.02, 0.5);
            let bend = -1.5 * pull / (r * r * r * r * r) * dt;
            let from = at;
            for side in 0..3 {
                way[side] += from[side] * bend;
                at[side] += way[side] * dt;
            }
            if from[1] * at[1] < 0.0 {
                let k = from[1] / (from[1] - at[1]);
                let (x, z) = (from[0] + (at[0] - from[0]) * k, from[2] + (at[2] - from[2]) * k);
                let (glow, cover) = disk(x, z, phase);
                light += left * glow;
                left *= 1.0 - cover;
            }
        }
        if !fell && near < 1.72 && near > 1.42 && left > 0.5 {
            return Some(Spot {
                light: light.max(0.72),
                part: Part::Accent,
            });
        }
        (light > 0.07).then(|| Spot {
            light: light.min(1.0),
            part: Part::Ink,
        })
    })
}

/// The light of the disk at a place, and how much it hides of what lies behind.
fn disk(x: f64, z: f64, phase: f64) -> (f64, f64) {
    let r = len2(x, z);
    if r <= 2.5 || r >= 6.6 {
        return (0.0, 0.0);
    }
    let around = z.atan2(x);
    // Two layers take turns, so the grain winds up without ever getting too fine.
    let grain: f64 = [0.0, 0.5]
        .into_iter()
        .map(|k| {
            let f = (phase * 3.0 + k) % 1.0;
            let w = around + (f - 0.5) * 15.0 * r.powf(-1.5);
            let coarse = noise(r * 5.2 + 3.0 * w.cos() + k * 40.0, 3.0 * w.sin() + 9.0);
            let fine = noise(r * 11.0 + 5.0 * w.cos(), 5.0 * w.sin() + k * 70.0);
            (coarse * 0.65 + fine * 0.35) * (1.0 - (2.0 * f - 1.0).abs())
        })
        .sum();
    let edge = ease((r - 2.5) / 0.35) * ease((6.6 - r) / 3.0);
    let strength = 0.35 + 1.25 * grain;
    let coming = (1.0 - 0.5 * x / r).powf(1.6);
    (edge * strength * coming * 0.78, (edge * strength * 0.8).min(0.85))
}

/// A ringed planet, and ez on its way past it.
pub(super) fn world(a: f64) -> Box<dyn Fn(f64, f64) -> Option<Spot> + Sync> {
    let axis = unit([-0.3, 0.9, 0.3]);
    let sun = unit([-0.62, 0.6, 0.5]);
    let t = ((a / TAU * 2.0) % 1.0) * 1.5 - 0.25;
    let (sx, sy) = (-1.7 + t * 3.4, -0.5 + t * 0.78 + 0.1 * (t * 4.0).sin());
    Box::new(move |u, v| {
        let dx = (u - sx) * 0.974 + (v - sy) * 0.225;
        let dy = -(u - sx) * 0.225 + (v - sy) * 0.974;
        let trail = dx <= -0.13 && dx > -0.95 && dy.abs() < 0.035 * (1.0 + dx * 0.7);
        if trail || (dx > -0.13 && dx < 0.13 && dy.abs() < (0.13 - dx) * 0.3) {
            return Some(Spot {
                light: if trail { (0.95 + dx).clamp(0.2, 0.9) } else { 1.0 },
                part: Part::Accent,
            });
        }
        let depth = WORLD * WORLD - u * u - v * v;
        let ground = (depth > 0.0).then(|| [u, v, depth.sqrt()]);
        let ring_z = -(u * axis[0] + v * axis[1]) / axis[2];
        let hidden = ground.is_some_and(|p| ring_z <= p[2]);
        let ring = if hidden { None } else { rings([u, v, ring_z], sun) };
        ring.or_else(|| ground.map(|p| surface(p, axis, sun, a)))
    })
}

const WORLD: f64 = 0.78;

fn surface(p: [f64; 3], axis: [f64; 3], sun: [f64; 3], a: f64) -> Spot {
    let n = p.map(|side| side / WORLD);
    let day = step(-0.12, 0.8, dot(n, sun));
    if day <= 0.03 {
        return Spot {
            light: 0.02,
            part: Part::Shade,
        };
    }
    let y = dot(n, axis);
    let across = unit(cross(axis, [0.0, 0.0, 1.0]));
    let g = dot(n, across).atan2(dot(n, cross(across, axis))) + a;
    let (s, c) = g.sin_cos();
    let clouds = noise(c * 1.7 + 9.0, s * 1.7 + y * 4.0) + 0.5 * noise(c * 4.0 + 20.0, s * 4.0 + y * 9.0);
    let band = 0.5 + 0.5 * (y * 15.0 + clouds * 3.4).sin();
    Spot {
        light: (day * (0.5 + 0.6 * band)).clamp(0.05, 1.0),
        part: Part::Ink,
    }
}

fn rings(p: [f64; 3], sun: [f64; 3]) -> Option<Spot> {
    let q = len3(p) / WORLD;
    if q <= 1.42 || q >= 2.05 {
        return None;
    }
    let k = (q - 1.42) / 0.63;
    if (k - 0.56).abs() < 0.05 {
        return None;
    }
    let light = (0.4 + 0.6 * noise(q * 26.0, 3.0)) * step(0.0, 0.06, k) * step(1.0, 0.9, k);
    if light <= 0.12 {
        return None;
    }
    let lit = dot(p, sun);
    let off = [p[0] - lit * sun[0], p[1] - lit * sun[1], p[2] - lit * sun[2]];
    Some(if lit < 0.0 && len3(off) < WORLD {
        Spot {
            light: 0.06,
            part: Part::Shade,
        }
    } else {
        Spot {
            light: (light * 0.62).clamp(0.1, 0.62),
            part: Part::Ink,
        }
    })
}

/// Stars rush past ez.
pub(super) fn warp(cols: u16, rows: u16, phase: f64) -> Frame {
    let mut frame = Frame::blank(cols, rows);
    let (c, r) = (f64::from(cols), f64::from(rows));
    for i in (0..230).map(f64::from) {
        let (s, co) = (hash(i, 1.0) * TAU).sin_cos();
        let h = hash(i, 2.0);
        let z = ((hash(i, 3.0) - phase * (3.0 + (h * 3.0).floor())) % 1.0 + 1.0) % 1.0;
        let at = 0.09 / (z + 0.045);
        if at < 0.24 {
            continue;
        }
        let from = (0.09 / (z + 0.045 + 0.1 + h * 0.16)).max(0.2);
        let long = ((at - from) * r * 2.4).ceil();
        for n in (0..=long.max(-1.0) as i32).map(f64::from).filter(|n| *n <= long) {
            let f = n / long.max(1.0);
            let q = from + (at - from) * f;
            let weight = round(1.0 + f * 9.0 * (0.35 + at * 0.6).min(1.0)).clamp(1.0, 9.0);
            let (x, y) = (c / 2.0 + co * q * r * 1.5, r / 2.0 + s * q * r * 0.75);
            stamp(&mut frame, x, y, cell(weight as usize, Part::Ink));
        }
    }
    let high = round(r * 0.3).max(3.0);
    stamp_ez(&mut frame, round(c / 2.0 - high), round((r - high) / 2.0), high, phase);
    frame
}
