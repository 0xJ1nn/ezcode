//! Draws the scene of Home in the colours of the look.

use std::f32::consts::TAU;

use ez_motion::Tone;
use ez_motion::scenes::FRAMES;
use ez_protocol::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::store::{AppState, HomeScene};
use crate::theme::{Palette, mix, ramp};

/// The shades from the top of a scene to its foot. Few of them, so neighbours share one and less is sent to the
/// terminal.
const SHADES: usize = 12;

/// Draws the scene in the middle of `area`, which is as high as the scene. In a look with light it catches the
/// shell's light: from ink at its top to rose, with a slow band of it passing.
pub(super) fn draw_scene(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let (cols, rows) = state.scene.size(area.width, area.height);
    if rows == 0 {
        return;
    }
    let left = area.x + (area.width - cols) / 2;
    let number = HomeScene::number(match state.motion {
        Motion::Full => state.tick_ms,
        Motion::Calm | Motion::Off => 0,
    });
    let drift = number as f32 / FRAMES as f32 * TAU * 2.0;
    let hues = [pal.ink, pal.cyan, pal.vio, pal.rose];
    let shades: [Color; SHADES] = std::array::from_fn(|step| ramp(&hues, step as f32 / (SHADES - 1) as f32));
    let frame = state.scene.frame(number, (cols, rows));
    for (row, j) in frame.chunks_exact(usize::from(cols)).zip(0_u16..) {
        for ((ch, tone), i) in row.iter().zip(0_u16..).filter(|((ch, _), _)| *ch != b' ') {
            let light = || {
                let (down, across) = (f32::from(j) / f32::from(rows), f32::from(i) / f32::from(cols));
                let at = down * 0.8 + across * 0.2 + 0.06 * (drift + f32::from(i) / 9.0).sin();
                shades[((at.max(0.0) * (SHADES - 1) as f32).round() as usize).min(SHADES - 1)]
            };
            let style = scene_style(*tone, light, pal);
            if let Some(cell) = buf.cell_mut((left + i, area.y + j)) {
                cell.set_char(char::from(*ch)).set_style(style);
            }
        }
    }
}

fn scene_style(tone: Tone, light: impl Fn() -> Color, pal: Palette) -> Style {
    match tone {
        Tone::Accent => pal.acc_bold(),
        Tone::Dim if pal.is_lit() => pal.fg(mix(pal.bg, light(), 0.5)),
        Tone::Ink | Tone::Text if pal.is_lit() => pal.fg(light()),
        Tone::Ink | Tone::Text | Tone::Dim => pal.for_tone(tone),
    }
}
