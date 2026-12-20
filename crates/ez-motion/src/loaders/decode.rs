//! The decode scene loader with deterministic scrambling seeded from time.

use crate::loader::{Frame, Tone};

const WORDS: [&str; 4] = ["plan ready", "tests passing", "3 notes saved", "needs you"];
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz/<>*+0123456789";
const PERIOD_MS: f64 = 2600.0;

/// Renders the decoding phrase centred vertically at row 4 (or the middle row if shorter).
pub fn frame(t_ms: u64, width: u16, height: u16) -> Frame {
    let mut frame = Frame::blank(width, height);
    if width == 0 || height == 0 {
        return frame;
    }
    let p = t_ms as f64 / PERIOD_MS;
    let word = WORDS[(p.floor() as usize) % WORDS.len()];
    let chars: Vec<char> = word.chars().collect();
    let revealed = ((p.fract() * chars.len() as f64 * 2.2).floor() as usize).min(chars.len());
    let x0 = usize::from(width).saturating_sub(chars.len()) / 2;
    let y = if height > 4 { 4 } else { usize::from(height) / 2 };
    let tick = t_ms / 50;
    for (i, ch) in chars.iter().copied().enumerate() {
        let (out_ch, tone) = if i < revealed || ch == ' ' {
            (ch, Tone::Accent)
        } else {
            let pick = scramble_index(i as u64, tick);
            (ALPHABET[pick] as char, Tone::Dim)
        };
        frame.set(x0 + i, y, out_ch, tone);
    }
    frame
}

fn scramble_index(pos: u64, tick: u64) -> usize {
    let mut hash = pos.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ tick.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ (hash >> 30)).wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^= hash >> 31;
    (hash as usize) % ALPHABET.len()
}
