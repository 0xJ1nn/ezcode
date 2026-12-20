//! The progress bar loader ported from the brand loader library.

use crate::loader::{Frame, Tone};

const LOOP_MS: f64 = 4200.0;
const BAR_WIDTH: usize = 22;

/// Renders the looping progress bar frame at timestamp `t_ms`.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    let mut frame = Frame::blank(width, height);
    if height == 0 || width == 0 {
        return frame;
    }
    frame.put_str(0, 0, "applying 6 changes", Tone::Ink);
    if height < 3 {
        return frame;
    }
    let v = ((t_ms as f64 % LOOP_MS) / (LOOP_MS * 0.85)).min(1.0);
    let filled = (v * BAR_WIDTH as f64).round() as usize;
    let pct = (v * 100.0).round() as u32;
    let mut x = 0usize;
    frame.set(x, 2, '[', Tone::Ink);
    x += 1;
    for i in 0..filled {
        let tone = if i + 1 == filled { Tone::Accent } else { Tone::Ink };
        frame.set(x, 2, '#', tone);
        x += 1;
    }
    for _ in filled..BAR_WIDTH {
        frame.set(x, 2, '·', Tone::Dim);
        x += 1;
    }
    let suffix = format!("] {pct:>3}%");
    frame.put_str(x, 2, &suffix, Tone::Ink);
    frame
}
