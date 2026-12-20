//! The linked-rings 3D loader used when connecting tools.

use crate::loader::Frame;
use crate::sdf::{ViewParams, render_d3, sd_torus};

const PARAMS: ViewParams = ViewParams {
    ax: 0.4,
    ..ViewParams::DEFAULT
};

/// Renders the linked-rings frame at `t_ms` for the given cell size.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    render_d3(t_ms, width, height, PARAMS, |x, y, z, _| {
        let a = sd_torus(x + 0.3, y, z, 0.42, 0.11);
        let b = sd_torus(x - 0.3, z, y, 0.42, 0.11);
        if a < b { (a, 0) } else { (b, 1) }
    })
}
