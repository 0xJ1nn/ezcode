//! A pane: a rounded hairline with its name set into the top edge.
//!
//! In a look with light a pane has a hue. It colours the hairline, sits under the name, and lights the pane from its
//! top edge. Every other look keeps a plain frame.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::light::glow;
use crate::kit::{fill, put_right, put_segs, put_str};
use crate::theme::{Hue, Palette};

/// How far forward a pane stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Depth {
    /// Part of the screen.
    #[default]
    Flat,
    /// Over the screen: a dialog, a list, a toast.
    Raised,
    /// It waits for the user, or ez is at work in it.
    Alive,
}

/// What a pane looks like.
#[derive(Debug, Clone, Copy)]
pub struct Pane<'a> {
    /// Its colour in a look with light.
    pub hue: Hue,
    /// How far forward it stands.
    pub depth: Depth,
    /// Its name first, then a word about it.
    pub title: &'a [(&'a str, Style)],
    /// Words at the right of the top edge.
    pub right: &'a [(&'a str, Style)],
    /// The strength of its light. `None` picks it from the depth.
    pub glow: Option<f32>,
}

impl<'a> Pane<'a> {
    /// A pane with a name.
    pub fn new(hue: Hue, title: &'a [(&'a str, Style)]) -> Self {
        Self {
            hue,
            depth: Depth::Flat,
            title,
            right: &[],
            glow: None,
        }
    }

    /// The same with words at the right of the top edge.
    pub fn right(self, right: &'a [(&'a str, Style)]) -> Self {
        Self { right, ..self }
    }

    /// The same at another depth.
    pub fn depth(self, depth: Depth) -> Self {
        Self { depth, ..self }
    }

    /// Draws it empty and returns the room inside.
    pub fn draw(&self, buf: &mut Buffer, area: Rect, pal: Palette) -> Rect {
        if area.width < 2 || area.height < 2 {
            return Rect::default();
        }
        let edge = self.edge(pal);
        let inner = Rect::new(area.x + 1, area.y + 1, area.width - 2, area.height - 2);
        fill(buf, area, pal.canvas());
        let light = if self.depth == Depth::Raised { 0.17 } else { 0.13 };
        glow(buf, inner, self.hue, self.glow.unwrap_or(light), pal);
        frame(buf, area, edge);
        if area.width > 6 {
            self.words(buf, area, pal);
        }
        inner
    }

    /// The colour of its hairline.
    pub fn edge(&self, pal: Palette) -> Style {
        if pal.is_lit() {
            let k = match self.depth {
                Depth::Flat => 0.42,
                Depth::Raised => 0.7,
                Depth::Alive => 1.0,
            };
            return pal.fg(pal.glow(self.hue, k));
        }
        match self.depth {
            Depth::Flat => pal.line(),
            Depth::Raised => pal.ink(),
            Depth::Alive => pal.fg(pal.hue_color(self.hue)),
        }
    }

    fn words(&self, buf: &mut Buffer, area: Rect, pal: Palette) {
        let room = area.width - 6;
        if let Some(((name, style), rest)) = self.title.split_first() {
            let tab = if pal.is_lit() { pal.name_tab(self.hue) } else { *style };
            let mut x = put_str(buf, area.x + 2, area.y, 1, " ", tab);
            x = put_str(buf, x, area.y, room, name.trim(), tab);
            x = put_str(buf, x, area.y, 1, " ", tab);
            if !rest.is_empty() {
                x = put_segs(buf, x, area.y, (area.right() - 3).saturating_sub(x), rest);
                put_str(buf, x, area.y, 1, " ", pal.text());
            }
        }
        let len = self.right.iter().map(|(text, _)| text.chars().count()).sum::<usize>() as u16;
        if len > 0 && len + 6 < area.width {
            let end = area.right() - 3;
            put_str(buf, end - len - 1, area.y, 1, " ", pal.text());
            put_right(buf, end, area.y, self.right);
            put_str(buf, end, area.y, 1, " ", pal.text());
        }
    }
}

/// Draws the hairline of a pane.
pub fn frame(buf: &mut Buffer, area: Rect, style: Style) {
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    for x in area.x + 1..right {
        put_str(buf, x, area.y, 1, "─", style);
        put_str(buf, x, bottom, 1, "─", style);
    }
    for y in area.y + 1..bottom {
        put_str(buf, area.x, y, 1, "│", style);
        put_str(buf, right, y, 1, "│", style);
    }
    for (x, y, corner) in [
        (area.x, area.y, "╭"),
        (right, area.y, "╮"),
        (area.x, bottom, "╰"),
        (right, bottom, "╯"),
    ] {
        put_str(buf, x, y, 1, corner, style);
    }
}
