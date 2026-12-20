//! The raised cube 3D loader used on Home, Intro, and planning states.

use crate::loader::Frame;
use crate::sdf::{ViewParams, render_d3, sd_box};

/// Renders the raised cube frame at `t_ms` for the given cell size.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    render_d3(t_ms, width, height, ViewParams::DEFAULT, |x, y, z, _| {
        let a = sd_box(x + 0.17, y + 0.17, z + 0.17, 0.5, 0.5, 0.5, 0.03);
        let b = sd_box(x - 0.51, y - 0.51, z - 0.51, 0.17, 0.17, 0.17, 0.02);
        if a < b { (a, 0) } else { (b, 1) }
    })
}
