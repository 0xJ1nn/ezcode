//! The scan sphere 3D loader with a moving accent band.

use crate::loader::Frame;
use crate::sdf::{ViewParams, render_d3, sd_sphere};

const PARAMS: ViewParams = ViewParams {
    ax: 0.3,
    ..ViewParams::DEFAULT
};

/// Renders the scan sphere frame at `t_ms` for the given cell size.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    render_d3(t_ms, width, height, PARAMS, |x, y, z, t| {
        let band = (y - (t / 700.0).sin() * 0.75).abs() < 0.09;
        (sd_sphere(x, y, z, 0.72), u8::from(band))
    })
}
