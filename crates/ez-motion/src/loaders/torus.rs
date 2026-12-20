//! The torus 3D loader used for thinking states.

use crate::loader::Frame;
use crate::sdf::{ViewParams, render_d3, sd_torus};

const PARAMS: ViewParams = ViewParams {
    ax: 0.9,
    wob: true,
    sp: 0.9,
    ..ViewParams::DEFAULT
};

/// Renders the torus frame at `t_ms` for the given cell size.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    render_d3(t_ms, width, height, PARAMS, |x, y, z, _| {
        (sd_torus(x, y, z, 0.6, 0.27), 0)
    })
}
