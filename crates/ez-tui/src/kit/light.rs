//! What panes, rows, lines and gauges are made of. Every helper leaves a look without light as it was.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::kit::{Segs, meter_segs, put_str, tint_rect};
use crate::theme::{Hue, Palette, mix, ramp};

/// Rows a pane's light reaches down from its top edge.
const REACH: u16 = 7;
/// What is left of the light below that.
const REST: f32 = 0.018;
/// Cells behind a travelling light that still glow.
const TAIL: f32 = 16.0;

/// A surface that runs from one colour to another, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wash {
    /// The colour at the left.
    pub from: Color,
    /// The colour at the right.
    pub to: Color,
}

impl Wash {
    /// From one hue at a strength to another. `None` in a look without light.
    pub fn new(from: (Hue, f32), to: (Hue, f32), pal: Palette) -> Option<Self> {
        pal.is_lit().then(|| Self {
            from: pal.glow(from.0, from.1),
            to: pal.glow(to.0, to.1),
        })
    }

    /// Between two hues in a look with light, and one plain colour elsewhere.
    pub fn or(from: (Hue, f32), to: (Hue, f32), plain: Color, pal: Palette) -> Self {
        Self::new(from, to, pal).unwrap_or_else(|| plain.into())
    }

    /// Paints it under what is already drawn.
    pub fn paint(self, buf: &mut Buffer, area: Rect) {
        if self.from == self.to {
            tint_rect(buf, area, self.from);
            return;
        }
        let area = area.intersection(buf.area);
        let last = f32::from(area.width.saturating_sub(1).max(1));
        for (step, x) in (area.left()..area.right()).enumerate() {
            let color = mix(self.from, self.to, step as f32 / last);
            for y in area.top()..area.bottom() {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.bg = color;
                }
            }
        }
    }
}

impl From<Color> for Wash {
    fn from(color: Color) -> Self {
        Self { from: color, to: color }
    }
}

/// Paints a surface that runs from one hue to another, in a look with light.
pub fn wash(buf: &mut Buffer, area: Rect, from: (Hue, f32), to: (Hue, f32), pal: Palette) {
    if let Some(wash) = Wash::new(from, to, pal) {
        wash.paint(buf, area);
    }
}

/// The light that falls into a pane from its top edge.
pub fn glow(buf: &mut Buffer, area: Rect, hue: Hue, k: f32, pal: Palette) {
    if !pal.is_lit() {
        return;
    }
    let reach = area.height.min(REACH);
    for row in 0..area.height {
        let near = 1.0 - f32::from(row) / f32::from(reach.max(1));
        let light = if row < reach { k * near.powf(1.6) } else { 0.0 };
        let line = Rect::new(area.x, area.y + row, area.width, 1);
        tint_rect(buf, line, pal.glow(hue, light + REST));
    }
}

/// A lit row: the one that is picked. Other looks get their second card step.
pub fn lit_row(buf: &mut Buffer, area: Rect, pal: Palette) {
    match Wash::new((Hue::Acc, 0.32), (Hue::Vio, 0.12), pal) {
        Some(wash) => wash.paint(buf, area),
        None => tint_rect(buf, area, pal.s2),
    }
}

/// A light on its way along a line, or no light when things stand still.
#[derive(Debug, Clone, Copy)]
pub struct Travel(Option<f32>);

impl Travel {
    /// Nothing moves.
    pub const STILL: Self = Self(None);

    /// The head of the light after `tick_ms`, one cell every `ms`, on a line of `cells` that starts over.
    pub fn at(tick_ms: u64, ms: u64, cells: usize) -> Self {
        let round = (cells as u64 + 24) * ms;
        Self(Some((tick_ms % round.max(1)) as f32 / ms as f32))
    }

    /// `base` as cell `index` shows it while the light passes in `hue`.
    pub fn on(self, base: Color, index: usize, hue: Color, ink: Color) -> Color {
        let Some(behind) = self.0.map(|head| head - index as f32) else {
            return base;
        };
        if !(0.0..TAIL).contains(&behind) {
            return base;
        }
        let bright = mix(hue, ink, (0.8 - behind / 7.0).max(0.0));
        mix(base, bright, 1.0 - behind / TAIL)
    }
}

/// A line that runs through hues.
#[derive(Debug, Clone, Copy)]
pub struct Beam<'a> {
    /// The hues it runs through.
    pub hues: &'a [Hue],
    /// How strong it is, 0 to 1.
    pub k: f32,
    /// What it is drawn with.
    pub sign: char,
    /// The light on it.
    pub travel: Travel,
}

impl Beam<'_> {
    /// The colour of each of `cells`.
    pub fn colors(&self, cells: usize, pal: Palette) -> Vec<Color> {
        let hues: Vec<Color> = self.hues.iter().map(|hue| pal.hue_color(*hue)).collect();
        let first = hues.first().copied().unwrap_or(pal.acc);
        let last = cells.saturating_sub(1).max(1) as f32;
        let color = |index| {
            let base = mix(pal.bg, ramp(&hues, index as f32 / last), self.k);
            self.travel.on(base, index, first, pal.ink)
        };
        (0..cells).map(color).collect()
    }

    /// Draws it over the cells of a row that hold `over`, so corners and words stay.
    pub fn draw_over(&self, buf: &mut Buffer, x: u16, y: u16, cells: u16, over: &str, pal: Palette) {
        let colors = self.colors(usize::from(cells), pal);
        for (x, color) in (x..).zip(colors) {
            let Some(cell) = buf.cell_mut((x, y)) else { continue };
            if cell.symbol() == over {
                cell.set_char(self.sign).fg = color;
            }
        }
    }

    /// The same as runs of text.
    pub fn segs(&self, cells: usize, pal: Palette) -> Segs {
        let colors = self.colors(cells, pal).into_iter();
        colors.map(|color| (self.sign.to_string(), pal.fg(color))).collect()
    }
}

/// A gauge: the full part runs through hues, the rest is a faint track of the same. Other looks get the plain meter.
pub fn gauge(share: f64, cells: usize, hues: &[Hue], pal: Palette) -> Segs {
    gauge_with('▆', share, cells, hues, pal)
}

/// The same drawn with another sign, such as a line for two gauges close to each other.
pub fn gauge_with(sign: char, share: f64, cells: usize, hues: &[Hue], pal: Palette) -> Segs {
    if !pal.is_lit() {
        return meter_segs(share, cells, pal);
    }
    let share = share.clamp(0.0, 1.0);
    let least = usize::from(share > 0.0);
    let full = ((share * cells as f64).round() as usize).clamp(least, cells.max(least));
    let beam = |k| Beam {
        hues,
        k,
        sign,
        travel: Travel::STILL,
    };
    let mut segs = beam(1.0).segs(cells, pal);
    segs.truncate(full);
    segs.extend(beam(0.2).segs(cells, pal).into_iter().skip(full));
    segs
}

/// What was added and removed as small squares, at least one of each kind there is.
pub fn squares(added: u64, removed: u64, cells: usize, pal: Palette) -> Segs {
    let share = added as f64 / (added + removed).max(1) as f64;
    let most = if removed > 0 { cells - 1 } else { cells };
    let least = usize::from(added > 0);
    let green = ((share * cells as f64).round() as usize).clamp(least, most);
    let rest = if removed > 0 { pal.err() } else { pal.rule() };
    vec![("■".repeat(green), pal.ok()), ("■".repeat(cells - green), rest)]
}

/// Columns coloured by height. Each value is 0 to 1; the last one is at the right.
pub fn columns(buf: &mut Buffer, area: Rect, values: &[f32], hues: &[Hue], pal: Palette) {
    const STEPS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let colors: Vec<Color> = hues.iter().map(|hue| pal.hue_color(*hue)).collect();
    let shown = values.len().min(usize::from(area.width));
    let values = &values[values.len() - shown..];
    let left = area.right() - shown as u16;
    for (x, value) in (left..).zip(values) {
        let eighths = value.clamp(0.0, 1.0) * f32::from(area.height) * 8.0;
        for row in 0..area.height {
            let part = eighths - f32::from(row) * 8.0;
            if part <= 0.4 {
                break;
            }
            let step = (part.round() as usize).clamp(1, 8) - 1;
            let color = if pal.is_lit() {
                ramp(&colors, (f32::from(row) + 0.5) / f32::from(area.height))
            } else {
                colors.first().copied().unwrap_or(pal.acc)
            };
            put_str(
                buf,
                x,
                area.bottom() - 1 - row,
                1,
                STEPS[step].encode_utf8(&mut [0; 4]),
                pal.fg(color),
            );
        }
    }
}

/// A light that runs around the edge of a pane: ez is at work in it.
pub fn around(buf: &mut Buffer, pane: Rect, hue: Hue, tick_ms: Option<u64>, pal: Palette) {
    const EDGE: [&str; 6] = ["╭", "╮", "╯", "╰", "─", "│"];
    const LONG: f32 = 22.0;
    if !pal.is_lit() || pane.width < 2 || pane.height < 2 {
        return;
    }
    let (w, h) = (pane.width, pane.height);
    let length = 2.0 * (f32::from(w) + f32::from(h)) - 4.0;
    let head = tick_ms.map(|ms| (ms as f32 / 26.0) % length);
    let (still, bright) = (pal.glow(hue, 0.55), pal.hue_color(hue));
    let mut paint = |x: u16, y: u16, at: u16| {
        let Some(cell) = buf.cell_mut((x, y)) else { return };
        if !EDGE.contains(&cell.symbol()) {
            return;
        }
        let behind = head.map(|head| (head - f32::from(at)).rem_euclid(length));
        cell.fg = match behind {
            Some(behind) if behind < LONG => {
                let light = mix(bright, pal.ink, (0.75 - behind / 9.0).max(0.0));
                mix(still, light, 1.0 - behind / LONG)
            }
            _ => still,
        };
    };
    let (right, bottom) = (pane.right() - 1, pane.bottom() - 1);
    for step in 0..w {
        paint(pane.x + step, pane.y, step);
        paint(right - step, bottom, w + h - 2 + step);
    }
    for step in 1..h - 1 {
        paint(right, pane.y + step, w - 1 + step);
        paint(pane.x, bottom - step, 2 * w + h - 3 + step);
    }
}
