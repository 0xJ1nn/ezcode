//! The object: the raised cube in the light of the look, as big as its place allows.

use ez_motion::Tone;
use ez_motion::loaders::raised;
use ez_protocol::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use crate::store::AppState;
use crate::theme::{Palette, mix, ramp};

/// How often the light on the object moves on. It drifts slowly, and each step is a new colour for every cell.
const DRIFT_MS: u64 = 300;
/// The shades from its top to its foot. Few of them, so neighbours share one and less is sent to the terminal.
const SHADES: usize = 12;

/// Draws the object in the middle of `area`. In a place too small for it, nothing.
pub(super) fn draw_object(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let (cols, rows) = raised::size(area.width, area.height);
    let t = if state.motion == Motion::Full { state.tick_ms } else { 0 };
    let frame = raised::frame(t, area.width, area.height);
    let (left, top) = ((area.width - cols) / 2, (area.height - rows) / 2);
    let drift = (t / DRIFT_MS * DRIFT_MS) as f32 / 1600.0;
    let colors = shades(pal);
    for (row, y) in frame.rows.iter().zip(0_u16..) {
        for (cell, x) in row.iter().zip(0_u16..) {
            if cell.ch == ' ' {
                continue;
            }
            let faint = matches!(cell.ch, '.' | ':' | '-');
            let (across, down) = (f32::from(x.saturating_sub(left)), f32::from(y.saturating_sub(top)));
            let band = 0.05 * (drift + across / 9.0).sin();
            let share = down / f32::from(rows) * 0.8 + across / f32::from(cols) * 0.2 + band;
            let light = colors[((share.max(0.0) * (SHADES - 1) as f32).round() as usize).min(SHADES - 1)];
            let style = match cell.tone {
                Tone::Accent if faint => pal.fg(mix(pal.bg, pal.acc, 0.55)).add_modifier(Modifier::BOLD),
                Tone::Accent => pal.acc_bold(),
                Tone::Ink | Tone::Text if pal.is_lit() => pal.fg(light),
                Tone::Dim if pal.is_lit() => pal.fg(mix(pal.bg, light, 0.52)),
                Tone::Ink | Tone::Text | Tone::Dim => pal.for_tone(cell.tone),
            };
            if let Some(shown) = buf.cell_mut((area.x + x, area.y + y)) {
                shown.set_char(cell.ch).set_style(style);
            }
        }
    }
}

fn shades(pal: Palette) -> [Color; SHADES] {
    let hues = [pal.ink, pal.cyan, pal.vio, pal.rose];
    std::array::from_fn(|step| ramp(&hues, step as f32 / (SHADES - 1) as f32))
}
