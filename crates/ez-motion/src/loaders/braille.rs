//! The braille spinner loader used for active thinking and tool waits.

use crate::loader::{Frame, Tone};

/// Braille frames in the exact order defined by the brand loader library.
pub const GLYPHS: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
/// Milliseconds each spinner frame stays on screen.
pub const STEP_MS: u64 = 80;
/// Default label shown beneath the spinner glyph.
pub const LABEL: &str = "Thinking";

/// Returns the active braille glyph for timestamp `t_ms`.
pub fn glyph(t_ms: u64) -> char {
    let idx = ((t_ms / STEP_MS) as usize) % GLYPHS.len();
    GLYPHS[idx]
}

/// Renders the braille spinner and optional label for timestamp `t_ms`.
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    let mut frame = Frame::blank(width, height);
    frame.set(0, 0, glyph(t_ms), Tone::Accent);
    if height >= 2 {
        frame.put_str(0, 1, LABEL, Tone::Dim);
    }
    frame
}
