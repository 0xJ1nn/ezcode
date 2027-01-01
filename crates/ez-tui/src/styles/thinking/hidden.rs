//! Hidden thinking style: keeps reasoning out of the active transcript.

use crate::kit::Block;
use crate::styles::DrawCtx;
use crate::styles::thinking::{ThinkingLook, ThinkingView};

/// Hidden thinking style.
pub struct Hidden;

impl ThinkingLook for Hidden {
    fn run(&self, _view: &ThinkingView, _width: u16, _ctx: &DrawCtx) -> Vec<Block> {
        Vec::new()
    }

    fn folded(&self, _view: &ThinkingView, _width: u16, _ctx: &DrawCtx) -> Vec<Block> {
        Vec::new()
    }
}
