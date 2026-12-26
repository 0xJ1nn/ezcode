//! The ship of the website: the same hull, in the light of the same studio.

use std::f64::consts::TAU;

use super::shape::{P3, Part, cross, dot, egg, hash, len3, step, unit};
use super::view::Spot;

/// The ship at one moment: its nose, its top and its side.
struct Ship {
    a: f64,
    nose: P3,
    top: P3,
    side: P3,
}

pub(super) fn starship(a: f64) -> Box<dyn Fn(f64, f64) -> Option<Spot> + Sync> {
    let nose = unit([0.8 + 0.03 * a.sin(), 0.4 + 0.05 * (a * 2.0).sin(), 0.16 + 0.1 * a.sin()]);
    let side = unit(cross(nose, [-0.3 + 0.34 * a.sin(), 0.62, 0.74]));
    let ship = Ship {
        a,
        nose,
        top: cross(side, nose),
        side,
    };
    let bob = 0.03 * (a * 3.0).sin();
    Box::new(move |u, v| ship.look(u, v - bob))
}

impl Ship {
    fn inside(&self, v: P3) -> P3 {
        [dot(v, self.nose), dot(v, self.top), dot(v, self.side)]
    }

    fn outside(&self, [p, q, r]: P3) -> P3 {
        std::array::from_fn(|side| self.nose[side] * p + self.top[side] * q + self.side[side] * r)
    }

    fn look(&self, u: f64, v: f64) -> Option<Spot> {
        let ray = unit([u * 0.16, v * 0.16, -1.0]);
        let (from, way) = (self.inside([u, v, 3.0]), self.inside(ray));
        let mut far = 1.6;
        for _ in 0..70 {
            let at = [from[0] + way[0] * far, from[1] + way[1] * far, from[2] + way[2] * far];
            let near = hull(at);
            if near < 0.003 {
                return Some(self.paint(at, ray));
            }
            far += near * 0.8;
            if far > 4.6 {
                break;
            }
        }
        let glow = self.flames(from, way);
        if glow > 0.09 {
            return Some(Spot {
                light: (0.22 + glow * 1.1).min(1.0),
                part: Part::Accent,
            });
        }
        self.star(u, v)
    }

    fn paint(&self, [x, y, z]: P3, ray: P3) -> Spot {
        const E: f64 = 0.004;
        if egg([x - 0.56, y - 0.145, z], [0.19, 0.06, 0.07]) < 0.008 {
            return Spot {
                light: 0.2,
                part: Part::Shade,
            };
        }
        let normal = unit([
            hull([x + E, y, z]) - hull([x - E, y, z]),
            hull([x, y + E, z]) - hull([x, y - E, z]),
            hull([x, y, z + E]) - hull([x, y, z - E]),
        ]);
        let n = unit(self.outside(normal));
        let k = 2.0 * dot(ray, n);
        let shine = self.studio([ray[0] - k * n[0], ray[1] - k * n[1], ray[2] - k * n[2]]);
        let sun = (-0.55 * n[0] + 0.75 * n[1] + 0.3 * n[2]).max(0.0);
        Spot {
            light: (0.16 + 0.5 * shine + 0.3 * sun).clamp(0.12, 1.0),
            part: Part::Ink,
        }
    }

    /// The light that comes from a direction: a wide lamp, a rim and a soft floor.
    fn studio(&self, d: P3) -> f64 {
        let w = d[1] + 0.16 * (d[0] * 3.1 + self.a).sin() + 0.1 * (d[2] * 4.3 - self.a).sin();
        0.1 * step(-0.1, 1.0, w)
            + 2.1 * step(0.2, 0.26, w) * step(0.48, 0.4, w)
            + 0.8 * step(0.66, 0.72, w) * step(0.86, 0.78, w)
            + 0.85 * step(-0.1, -0.28, w) * step(-1.0, -0.34, w)
            + 0.2 * step(-0.5, -0.85, w)
    }

    fn flames(&self, from: P3, way: P3) -> f64 {
        let flame = |side: f64| {
            let w = [from[0] + 0.16, from[1], from[2] - 0.46 * side];
            let (along, slant) = (dot(w, way), way[0]);
            let q = ((w[0] - along * slant) / (1.0 - slant * slant)).min(0.0);
            let t = q * way[0] - along;
            let far = len3([w[0] + way[0] * t - q, w[1] + way[1] * t, w[2] + way[2] * t]);
            let long = -q;
            let wide = 0.055 + 0.035 * long + 0.012 * (long * 16.0 - self.a * 24.0).sin();
            (-far * far / (wide * wide)).exp() * (-long * 0.95).exp() * (1.0 - (-long * 18.0).exp())
        };
        flame(-1.0) + flame(1.0)
    }

    /// Stars pass in lanes along the way the ship flies.
    fn star(&self, u: f64, v: f64) -> Option<Spot> {
        let way = unit([self.nose[0], self.nose[1], 0.0]);
        let lane = ((u * -way[1] + v * way[0]) * 15.0).floor();
        let h = hash(lane, 5.0);
        let speed = 3.0 + (h * 5.0).floor();
        let along = (u * way[0] + v * way[1]) / 3.4 + h * 7.0 + self.a / TAU * speed;
        let along = (along % 1.0 + 1.0) % 1.0;
        (h > 0.7 && along < 0.015 + h * 0.03).then_some(Spot {
            light: 0.12 + 0.2 * h,
            part: Part::Shade,
        })
    }
}

fn hull([x, y, z]: P3) -> f64 {
    let z = z.abs();
    let h = (((x - 1.02) * -1.76 + y * -0.05 + z * 0.98) / 4.0605).clamp(0.0, 1.0);
    let thick = (0.09 + 0.16 * h.sqrt()) * (1.0 - 0.62 * h * h * h);
    let wing = (len3([x - 1.02 + 1.76 * h, (y + 0.05 * h) * 3.0, z - 0.98 * h]) - thick) / 3.0;
    let blend = |a: f64, b: f64, k: f64| {
        let t = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b + (a - b) * t - k * t * (1.0 - t)
    };
    let body = egg([x - 0.34, y - 0.03, z], [0.6, 0.115, 0.15]);
    let cabin = egg([x - 0.5, y - 0.115, z], [0.26, 0.06, 0.075]);
    blend(blend(wing, body, 0.2), cabin, 0.05)
}
