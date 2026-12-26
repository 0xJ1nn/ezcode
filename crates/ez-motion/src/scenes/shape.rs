//! Distances to simple solids, and the small maths the scenes share.

/// A point or a direction in space.
pub(super) type P3 = [f64; 3];

/// What a surface is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The body of the object.
    Ink,
    /// The one part that stands for ez.
    Accent,
    /// Dark glass, and what lies in shadow.
    Shade,
}

/// The nearest surface found so far from one point.
#[derive(Debug, Clone, Copy)]
pub(super) struct Near {
    pub(super) far: f64,
    pub(super) part: Part,
}

impl Near {
    pub(super) const NOTHING: Self = Self {
        far: 9.0,
        part: Part::Ink,
    };

    pub(super) fn add(&mut self, far: f64, part: Part) {
        if far < self.far {
            *self = Self { far, part };
        }
    }
}

pub(super) fn len2(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

pub(super) fn len3([x, y, z]: P3) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

pub(super) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn unit(v: P3) -> P3 {
    let len = len3(v);
    v.map(|n| n / len)
}

/// Slow at both ends, from 0 to 1.
pub(super) fn ease(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Eased from 0 at `from` to 1 at `to`.
pub(super) fn step(from: f64, to: f64, x: f64) -> f64 {
    ease((x - from) / (to - from))
}

/// The same number from 0 to 1 for the same place, and no pattern between places.
pub(super) fn hash(i: f64, j: f64) -> f64 {
    let v = (i * 127.1 + j * 311.7).sin() * 43_758.545_3;
    v - v.floor()
}

pub(super) fn noise(x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let (f, g) = (ease(x - i), ease(y - j));
    let between = |a: f64, b: f64, k: f64| a + (b - a) * k;
    between(
        between(hash(i, j), hash(i + 1.0, j), f),
        between(hash(i, j + 1.0), hash(i + 1.0, j + 1.0), f),
        g,
    )
}

pub(super) fn egg([x, y, z]: P3, [a, b, c]: P3) -> f64 {
    let k = len3([x / a, y / b, z / c]);
    let n = len3([x / a / a, y / b / b, z / c / c]);
    if n < 1e-6 { -a.min(b).min(c) } else { k * (k - 1.0) / n }
}

/// Signed distance to a closed outline.
pub(super) fn outline(x: f64, y: f64, points: &[[f64; 2]]) -> f64 {
    let (mut near, mut side) = (1e9_f64, 1.0);
    let before = points.last().into_iter().chain(points);
    for (to, from) in points.iter().zip(before) {
        let (ex, ey) = (from[0] - to[0], from[1] - to[1]);
        let (wx, wy) = (x - to[0], y - to[1]);
        let h = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let (dx, dy) = (wx - ex * h, wy - ey * h);
        near = near.min(dx * dx + dy * dy);
        let (above, below, left) = (y >= to[1], y < from[1], ex * wy > ey * wx);
        if (above && below && left) || (!above && !below && !left) {
            side = -side;
        }
    }
    side * near.sqrt()
}

/// A flat outline given a half thickness.
pub(super) fn slab(flat: f64, z: f64, h: f64) -> f64 {
    flat.max(z.abs() - h)
}
