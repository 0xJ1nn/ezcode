//! The crew 3D loader showing three spheres with one highlighted.

use crate::loader::Frame;
use crate::sdf::{ViewParams, render_d3, sd_sphere};

const PARAMS: ViewParams = ViewParams {
    ax: 0.25,
    ..ViewParams::DEFAULT
};

/// Renders the crew spheres frame at `t_ms` for the given cell size.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    render_d3(t_ms, width, height, PARAMS, |x, y, z, _| {
        let a = sd_sphere(x, y - 0.42, z, 0.3);
        let b = sd_sphere(x + 0.46, y + 0.36, z, 0.3);
        let c = sd_sphere(x - 0.46, y + 0.36, z, 0.3);
        let m = a.min(c);
        if b < m { (b, 1) } else { (m, 0) }
    })
}
