//! In the prompt bar style: dials set into the edge of the prompt.

use ratatui::layout::Rect;

use crate::styles::DrawCtx;
use crate::styles::bar::{BarLook, Dial};

/// In the prompt bar style.
pub struct Prompt;

impl BarLook for Prompt {
    fn rows(&self, _width: u16) -> u16 {
        1
    }

    fn in_prompt(&self) -> bool {
        true
    }

    fn draw(&self, ctx: &mut DrawCtx, x: u16, _y: u16, _dials: &[Dial]) -> u16 {
        let _ = ctx;
        x
    }

    fn dial_rects(&self, _x: u16, _y: u16, _dials: &[Dial], _width: u16) -> Vec<(Rect, &'static str)> {
        Vec::new()
    }
}
