//! Where an object is seen from, and the light it stands in: one close light from the upper left, a soft one from the
//! right.

use super::shape::{Near, P3, Part, len3};

/// How much nearer things grow.
const PERSPECTIVE: f64 = 0.2;
const KEY: P3 = [-1.7, 2.1, 2.5];
const FILL: P3 = [2.6, 0.5, 2.2];

/// How an object moves over the loop.
#[derive(Debug, Clone, Copy)]
pub(super) enum Turn {
    /// To either side by this angle and back.
    Sway(f64),
    /// All the way round.
    Spin,
}

/// Where an object is seen from.
#[derive(Debug, Clone, Copy)]
pub(super) struct View {
    pub(super) yaw: f64,
    pub(super) pitch: f64,
    pub(super) turn: Turn,
    /// Leans the picture.
    pub(super) roll: f64,
    /// Leans the axis the object turns on.
    pub(super) tilt: f64,
}

impl View {
    pub(super) const fn sway(yaw: f64, pitch: f64, by: f64) -> Self {
        Self {
            yaw,
            pitch,
            turn: Turn::Sway(by),
            roll: 0.0,
            tilt: 0.0,
        }
    }

    pub(super) const fn spin(yaw: f64, pitch: f64) -> Self {
        Self {
            yaw,
            pitch,
            turn: Turn::Spin,
            roll: 0.0,
            tilt: 0.0,
        }
    }

    pub(super) const fn roll(self, roll: f64) -> Self {
        Self { roll, ..self }
    }

    pub(super) const fn tilt(self, tilt: f64) -> Self {
        Self { tilt, ..self }
    }
}

/// The nearest surface of an object to a point, at a moment of the loop given as an angle.
pub(super) type Solid = fn(&mut Near, P3, f64);

/// How light a spot is, from 0 to 1, and what it belongs to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spot {
    pub(super) light: f64,
    pub(super) part: Part,
}

/// An object at one moment, ready to be looked at.
pub(super) struct Eye {
    solid: Solid,
    angle: f64,
    yaw: (f64, f64),
    pitch: (f64, f64),
    roll: (f64, f64),
    tilt: (f64, f64),
    key: P3,
    fill: P3,
}

impl Eye {
    pub(super) fn new(view: View, solid: Solid, angle: f64) -> Self {
        let turned = match view.turn {
            Turn::Sway(by) => angle.sin() * by,
            Turn::Spin => angle,
        };
        let mut eye = Self {
            solid,
            angle,
            yaw: (view.yaw + turned).sin_cos(),
            pitch: view.pitch.sin_cos(),
            roll: view.roll.sin_cos(),
            tilt: view.tilt.sin_cos(),
            key: KEY,
            fill: FILL,
        };
        eye.key = eye.inside(KEY);
        eye.fill = eye.inside(FILL);
        eye
    }

    /// From the picture's directions to the object's own.
    fn inside(&self, [x, y, depth]: P3) -> P3 {
        let ((sy, cy), (sp, cp)) = (self.yaw, self.pitch);
        let ((sr, cr), (st, ct)) = (self.roll, self.tilt);
        let (x0, y0) = (x * cr + y * sr, -x * sr + y * cr);
        let (up, out) = (y0 * cp + depth * sp, -y0 * sp + depth * cp);
        let (x1, y1) = (x0 * ct + up * st, -x0 * st + up * ct);
        [x1 * cy - out * sy, y1, x1 * sy + out * cy]
    }

    fn near(&self, p: P3) -> Near {
        let mut near = Near::NOTHING;
        (self.solid)(&mut near, p, self.angle);
        near
    }

    /// Follows the ray through a point of the picture.
    pub(super) fn look(&self, u: f64, v: f64) -> Option<Spot> {
        let close = 1.0 - PERSPECTIVE * 0.82;
        let from = self.inside([u * close, v * close, 3.2]);
        let len = ((u * u + v * v) * PERSPECTIVE * PERSPECTIVE * 0.066 + 1.0).sqrt();
        let bend = |side: f64| side * PERSPECTIVE * 0.257 / len;
        let ray = self.inside([bend(u), bend(v), -1.0 / len]);
        let at = |far: f64| [from[0] + ray[0] * far, from[1] + ray[1] * far, from[2] + ray[2] * far];
        let mut far = 1.5;
        let mut last = Near::NOTHING;
        for _ in 0..72 {
            last = self.near(at(far));
            if last.far < 0.004 {
                break;
            }
            far += last.far;
            if far > 5.0 {
                return None;
            }
        }
        // A ray that grazes an edge runs out of steps right beside it.
        if last.far >= 0.02 {
            return None;
        }
        let light = self.light(at(far));
        let light = match last.part {
            Part::Ink => light,
            Part::Accent => 0.3 + 0.7 * light,
            Part::Shade => light * 0.3,
        };
        Some(Spot { light, part: last.part })
    }

    fn light(&self, p: P3) -> f64 {
        const E: f64 = 0.003;
        let near = |x: f64, y: f64, z: f64| self.near([p[0] + x, p[1] + y, p[2] + z]).far;
        let normal = [
            near(E, 0.0, 0.0) - near(-E, 0.0, 0.0),
            near(0.0, E, 0.0) - near(0.0, -E, 0.0),
            near(0.0, 0.0, E) - near(0.0, 0.0, -E),
        ];
        let len = match len3(normal) {
            0.0 => 1.0,
            len => len,
        };
        let lit = |lamp: P3| {
            let to = [lamp[0] - p[0], lamp[1] - p[1], lamp[2] - p[2]];
            let far = len3(to);
            let facing = (normal[0] * to[0] + normal[1] * to[1] + normal[2] * to[2]) / len / far;
            facing.max(0.0) * (2.02 - far * 0.3).clamp(0.5, 1.12)
        };
        (0.06 + 0.92 * lit(self.key) + 0.26 * lit(self.fill)).min(1.0)
    }
}
