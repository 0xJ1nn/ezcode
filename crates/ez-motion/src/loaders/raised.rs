//! The raised cube, fitted to whatever room it gets: Home, setup and empty sessions.

use crate::loader::{Frame, Tone};
use crate::sdf::{RAMP, hypot3, sd_box};

type Vec3 = (f64, f64, f64);

/// How wide and high the object is over its whole sway, and how far its middle lies below the origin.
const WIDTH: f64 = 1.936_666_666_666_666_5;
const HEIGHT: f64 = 1.696_666_666_666_667;
const MIDDLE: f64 = -0.093_333_333_333_333_38;
/// Width of a cell against its height.
const ASPECT: f64 = 0.5;
/// How much nearer things grow.
const PERSPECTIVE: f64 = 0.2;
/// The turn and tilt of the mark, and how far it sways to either side.
const YAW: f64 = -0.62;
const PITCH: f64 = 0.44;
const SWAY: f64 = 0.3;
/// The light of the brand.
const KEY: Vec3 = (-1.7, 2.1, 2.5);
/// A soft light from the other side, so the shaded face stays solid.
const FILL: Vec3 = (2.6, 0.5, 2.2);
/// Fewer rows cannot show it, so it steps aside.
pub const LEAST_ROWS: u16 = 6;

/// What a ray met: how light the spot is, and whether it belongs to the small cube.
#[derive(Debug, Clone, Copy)]
struct Spot {
    light: f64,
    small: bool,
}

/// The columns and rows the object fills inside a box, or none when the box is too small for it.
pub fn size(width: u16, height: u16) -> (u16, u16) {
    let rows = height.min((f64::from(width) * ASPECT * HEIGHT / WIDTH).floor() as u16);
    if rows < LEAST_ROWS {
        return (0, 0);
    }
    let cols = (f64::from(rows) * WIDTH / HEIGHT / ASPECT).ceil() as u16;
    (cols.min(width), rows)
}

/// Renders the object at `t_ms`, as big as the box allows and in its middle.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    let mut frame = Frame::blank(width, height);
    let (cols, rows) = size(width, height);
    let (left, top) = (usize::from((width - cols) / 2), usize::from((height - rows) / 2));
    let eye = Eye::new(t_ms, cols, rows);
    let (cols, rows) = (usize::from(cols), usize::from(rows));
    let middles: Vec<Vec<Option<Spot>>> = (0..rows)
        .map(|y| (0..cols).map(|x| eye.look(x as f64 + 0.5, y as f64 + 0.5)).collect())
        .collect();
    for y in 0..rows {
        for x in 0..cols {
            let Some((spot, cover)) = cell(&eye, &middles, x, y) else {
                continue;
            };
            let step = 1 + ((spot.light * (0.45 + 0.55 * cover) * 9.0) as usize).min(8);
            let tone = match (spot.small, step < 4) {
                (true, _) => Tone::Accent,
                (false, true) => Tone::Dim,
                (false, false) => Tone::Ink,
            };
            frame.set(left + x, top + y, RAMP[step], tone);
        }
    }
    frame
}

/// The light in one cell and how much of it is covered. An edge that runs through it gets four more rays, so the
/// cell is as heavy as the part of it that is covered.
fn cell(eye: &Eye, middles: &[Vec<Option<Spot>>], x: usize, y: usize) -> Option<(Spot, f64)> {
    let middle = middles[y][x];
    let at = |x: Option<usize>, y: Option<usize>| *middles.get(y?)?.get(x?)?;
    let around = [
        at(Some(x), y.checked_sub(1)),
        at(Some(x), y.checked_add(1)),
        at(x.checked_sub(1), Some(y)),
        at(x.checked_add(1), Some(y)),
    ];
    if around.into_iter().all(|other| alike(middle, other)) {
        return middle.map(|spot| (spot, 1.0));
    }
    let corners = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    let hits: Vec<Spot> = corners
        .into_iter()
        .filter_map(|(dx, dy)| eye.look(x as f64 + dx, y as f64 + dy))
        .collect();
    if hits.is_empty() {
        return None;
    }
    let count = hits.len() as f64;
    let spot = Spot {
        light: hits.iter().map(|spot| spot.light).sum::<f64>() / count,
        small: hits.iter().filter(|spot| spot.small).count() * 2 >= hits.len(),
    };
    Some((spot, count / 4.0))
}

fn alike(a: Option<Spot>, b: Option<Spot>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.small == b.small && (a.light - b.light).abs() < 0.12,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// Where the object is seen from at one moment.
struct Eye {
    cols: f64,
    rows: f64,
    cell: f64,
    yaw: (f64, f64),
    pitch: (f64, f64),
    key: Vec3,
    fill: Vec3,
}

impl Eye {
    fn new(t_ms: u64, cols: u16, rows: u16) -> Self {
        let yaw = YAW + (t_ms as f64 / 1000.0 * 0.55).sin() * SWAY;
        let mut eye = Self {
            cols: f64::from(cols),
            rows: f64::from(rows),
            cell: HEIGHT / f64::from(rows.max(1)),
            yaw: yaw.sin_cos(),
            pitch: PITCH.sin_cos(),
            key: KEY,
            fill: FILL,
        };
        eye.key = eye.turn(KEY);
        eye.fill = eye.turn(FILL);
        eye
    }

    /// From the screen's directions to the object's.
    fn turn(&self, (x, y, depth): Vec3) -> Vec3 {
        let (sy, cy) = self.yaw;
        let (sp, cp) = self.pitch;
        let (up, out) = (y * cp + depth * sp, -y * sp + depth * cp);
        (x * cy + out * sy, up, -x * sy + out * cy)
    }

    /// Follows the ray through a point of the frame.
    fn look(&self, x: f64, y: f64) -> Option<Spot> {
        let u = (x - self.cols / 2.0) * self.cell * ASPECT;
        let v = (self.rows / 2.0 - y) * self.cell + MIDDLE;
        let near = 1.0 - PERSPECTIVE * 0.82;
        let from = self.turn((u * near, v * near, 3.2));
        let bend = PERSPECTIVE * 0.257;
        let len = ((u * u + v * v) * PERSPECTIVE * PERSPECTIVE * 0.066 + 1.0).sqrt();
        let dir = self.turn((u * bend / len, v * bend / len, -1.0 / len));
        let along = |far: f64| (from.0 + dir.0 * far, from.1 + dir.1 * far, from.2 + dir.2 * far);
        let mut far = 1.4;
        let mut last = (f64::MAX, false);
        for _ in 0..56 {
            last = cubes(along(far));
            if last.0 < 0.004 {
                break;
            }
            far += last.0;
            if far > 5.0 {
                return None;
            }
        }
        // A ray that grazes an edge runs out of steps right beside it.
        (last.0 < 0.02).then(|| Spot {
            light: self.light_at(along(far)),
            small: last.1,
        })
    }

    fn light_at(&self, at: Vec3) -> f64 {
        const E: f64 = 0.003;
        let near = |x: f64, y: f64, z: f64| cubes((at.0 + x, at.1 + y, at.2 + z)).0;
        let normal = (
            near(E, 0.0, 0.0) - near(-E, 0.0, 0.0),
            near(0.0, E, 0.0) - near(0.0, -E, 0.0),
            near(0.0, 0.0, E) - near(0.0, 0.0, -E),
        );
        let len = hypot3(normal.0, normal.1, normal.2).max(f64::MIN_POSITIVE);
        let lit = |lamp: Vec3| {
            let to = (lamp.0 - at.0, lamp.1 - at.1, lamp.2 - at.2);
            let far = hypot3(to.0, to.1, to.2);
            let facing = (normal.0 * to.0 + normal.1 * to.1 + normal.2 * to.2) / len / far;
            facing.max(0.0) * (2.02 - far * 0.3).clamp(0.5, 1.12)
        };
        (0.06 + 0.92 * lit(self.key) + 0.26 * lit(self.fill)).min(1.0)
    }
}

/// How far the nearest of the two cubes is, and whether it is the small one.
fn cubes((x, y, z): Vec3) -> (f64, bool) {
    let big = sd_box(x + 0.17, y + 0.17, z + 0.17, 0.5, 0.5, 0.5, 0.015);
    let small = sd_box(x - 0.51, y - 0.51, z - 0.51, 0.17, 0.17, 0.17, 0.015);
    if big < small { (big, false) } else { (small, true) }
}

#[cfg(test)]
mod tests {
    use super::{LEAST_ROWS, frame, size};

    #[test]
    fn it_fills_its_box_over_its_whole_sway() {
        for (width, height) in [(76, 9), (116, 20), (156, 30), (40, 30), (196, 40)] {
            let (cols, rows) = size(width, height);
            assert!(rows == height || cols + 4 > width, "{width}x{height}: {cols}x{rows}");
            // It is lower at one end of its sway than at the other, so the box is filled over the whole of it.
            let sways: Vec<String> = [0, 2856, 8568].map(|t| frame(t, width, height).to_plain_text()).into();
            let drawn = |y: usize| {
                sways
                    .iter()
                    .any(|shown| shown.lines().nth(y).is_some_and(|line| !line.trim().is_empty()))
            };
            let filled = (0..usize::from(height)).filter(|y| drawn(*y)).count();
            assert!(
                filled + 1 >= usize::from(rows),
                "{width}x{height}: {filled} of {rows} rows"
            );
        }
    }

    #[test]
    fn a_box_too_small_for_it_stays_empty() {
        assert_eq!(size(80, LEAST_ROWS - 1), (0, 0));
        assert_eq!(size(8, 40), (0, 0));
        assert!(frame(0, 80, 3).to_plain_text().trim().is_empty());
        assert_eq!(frame(0, 0, 0).rows.len(), 0);
    }
}
