//! Signed-distance ray marcher ported verbatim from the ezCODE loader library.

use crate::loader::{Cell, Frame, Tone};

/// Default character cell width-to-height ratio matching Geist Mono at 11px/1.12.
pub const DEFAULT_CELL_ASPECT: f64 = 0.55;
/// Luminance ramp from empty space to densest ASCII glyph.
pub const RAMP: [char; 10] = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];

/// Rotation and zoom parameters for a 3D SDF loader.
#[derive(Debug, Clone, Copy)]
pub struct ViewParams {
    /// Base X rotation in radians.
    pub ax: f64,
    /// Base Y rotation in radians.
    pub ay0: f64,
    /// Y rotation angular speed in radians per second.
    pub sp: f64,
    /// Base zoom factor before the library's `1.12` multiplier.
    pub z: f64,
    /// Whether to add the sinusoidal X wobble (`sin(t / 1700) * 0.2`).
    pub wob: bool,
}

impl ViewParams {
    /// Default parameters matching `d3(kind, {})`.
    pub const DEFAULT: Self = Self {
        ax: 0.42,
        ay0: 0.4,
        sp: 0.55,
        z: 1.1,
        wob: false,
    };
}

/// Signed distance to a rounded box centred at the origin.
pub(crate) fn sd_box(x: f64, y: f64, z: f64, bx: f64, by: f64, bz: f64, r: f64) -> f64 {
    let qx = x.abs() - bx + r;
    let qy = y.abs() - by + r;
    let qz = z.abs() - bz + r;
    let outside = hypot3(qx.max(0.0), qy.max(0.0), qz.max(0.0));
    let inside = qx.max(qy.max(qz)).min(0.0);
    outside + inside - r
}

/// Signed distance to a sphere centred at the origin.
pub(crate) fn sd_sphere(x: f64, y: f64, z: f64, r: f64) -> f64 {
    hypot3(x, y, z) - r
}

/// Signed distance to a torus in the XZ plane centred at the origin.
pub(crate) fn sd_torus(x: f64, y: f64, z: f64, major: f64, minor: f64) -> f64 {
    let radial = x.hypot(z) - major;
    radial.hypot(y) - minor
}

/// Euclidean length of a 3D vector.
#[inline]
pub(crate) fn hypot3(x: f64, y: f64, z: f64) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

/// Renders one 3D SDF frame at timestamp `t_ms` using the default cell aspect ratio.
pub(crate) fn render_d3(
    t_ms: u64,
    width: u16,
    height: u16,
    params: ViewParams,
    field: impl Fn(f64, f64, f64, f64) -> (f64, u8),
) -> Frame {
    let t = t_ms as f64;
    let ay = params.ay0 + (t / 1000.0) * params.sp;
    let ax = if params.wob {
        params.ax + (t / 1700.0).sin() * 0.2
    } else {
        params.ax
    };
    march(
        width,
        height,
        ax,
        ay,
        params.z * 1.12,
        DEFAULT_CELL_ASPECT,
        |x, y, z| field(x, y, z, t),
    )
}

/// Ray-marches `field` into a cell frame at the supplied angles, zoom, and aspect ratio.
pub fn march(
    cols: u16,
    rows: u16,
    ax: f64,
    ay: f64,
    zoom: f64,
    cell_aspect: f64,
    field: impl Fn(f64, f64, f64) -> (f64, u8),
) -> Frame {
    let mut frame = Frame::blank(cols, rows);
    if cols == 0 || rows == 0 {
        return frame;
    }
    let (s1, c1) = ay.sin_cos();
    let (s2, c2) = ax.sin_cos();
    let tr = |x: f64, y: f64, z: f64| {
        let rx = x * c1 - z * s1;
        let rz = x * s1 + z * c1;
        (rx, y * c2 + rz * s2, -y * s2 + rz * c2)
    };
    let dir = tr(0.0, 0.0, -1.0);
    let ln = hypot3(-0.5, 0.62, 0.6);
    let light = tr(-0.5 / ln, 0.62 / ln, 0.6 / ln);
    let ch = 2.25 / f64::from(rows) / zoom;
    let cw = ch * cell_aspect;
    let half_w = f64::from(cols) / 2.0;
    let half_h = f64::from(rows) / 2.0;
    for (j, row) in frame.rows.iter_mut().enumerate() {
        let oy = (half_h - j as f64 - 0.5) * ch;
        for (i, slot) in row.iter_mut().enumerate() {
            let ox = (i as f64 + 0.5 - half_w) * cw;
            let origin = tr(ox, oy, 3.0);
            if let Some(cell) = trace_pixel(origin, dir, light, &field) {
                *slot = cell;
            }
        }
    }
    frame
}

fn trace_pixel(
    origin: (f64, f64, f64),
    dir: (f64, f64, f64),
    light: (f64, f64, f64),
    field: &impl Fn(f64, f64, f64) -> (f64, u8),
) -> Option<Cell> {
    let mut t = 1.75;
    let mut hit = None;
    for _ in 0..50 {
        let px = origin.0 + dir.0 * t;
        let py = origin.1 + dir.1 * t;
        let pz = origin.2 + dir.2 * t;
        let (dist, flag) = field(px, py, pz);
        if dist < 0.004 {
            hit = Some((px, py, pz, flag));
            break;
        }
        t += dist;
        if t > 4.3 {
            break;
        }
    }
    let (hx, hy, hz, flag) = hit?;
    Some(shade(hx, hy, hz, flag, dir, light, field))
}

fn shade(
    hx: f64,
    hy: f64,
    hz: f64,
    flag: u8,
    dir: (f64, f64, f64),
    light: (f64, f64, f64),
    field: &impl Fn(f64, f64, f64) -> (f64, u8),
) -> Cell {
    let e = 0.004;
    let k1 = field(hx + e, hy - e, hz - e).0;
    let k2 = field(hx - e, hy - e, hz + e).0;
    let k3 = field(hx - e, hy + e, hz - e).0;
    let k4 = field(hx + e, hy + e, hz + e).0;
    let mut nx = k1 - k2 - k3 + k4;
    let mut ny = -k1 - k2 + k3 + k4;
    let mut nz = -k1 + k2 - k3 + k4;
    let nl = hypot3(nx, ny, nz);
    let inv = if nl == 0.0 { 1.0 } else { 1.0 / nl };
    nx *= inv;
    ny *= inv;
    nz *= inv;
    let dif = (nx * light.0 + ny * light.1 + nz * light.2).max(0.0);
    let fac = (-(nx * dir.0 + ny * dir.1 + nz * dir.2)).max(0.0);
    let lum = (0.08 + 0.78 * dif + 0.22 * (1.0 - fac) * (1.0 - fac)).min(1.0);
    let idx = 1 + ((lum * 9.0).floor() as usize).min(8);
    let tone = if flag != 0 {
        Tone::Accent
    } else if idx < 4 {
        Tone::Dim
    } else {
        Tone::Ink
    };
    Cell::new(RAMP[idx], tone)
}
