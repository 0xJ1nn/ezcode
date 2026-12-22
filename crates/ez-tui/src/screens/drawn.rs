//! Remembers how finished transcript items look, so a long session draws as fast as a short one.

use std::rc::Rc;

use ez_core::{Look, StyleChoices};

use crate::kit::Block;
use crate::store::TranscriptItem;

/// Everything outside an item that changes how it looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Frame {
    pub width: usize,
    pub look: Look,
    pub timestamps: bool,
    pub styles: StyleChoices,
}

/// One drawn item.
#[derive(Debug, Clone)]
pub(super) struct Drawn {
    state: ItemState,
    pub blocks: Rc<Vec<Block>>,
    pub height: usize,
}

/// The drawn items of one session, by their place in the transcript.
#[derive(Debug, Clone, Default)]
pub struct DrawnItems {
    frame: Option<Frame>,
    items: Vec<Option<Drawn>>,
}

/// What can still change in an item that is otherwise finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ItemState {
    kind: u8,
    length: usize,
    flag: bool,
}

impl DrawnItems {
    /// Forgets everything, which is needed when items are removed.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Prepares for drawing in this frame; a different one makes every drawn item useless.
    pub(super) fn begin(&mut self, frame: Frame, count: usize) {
        if self.frame.as_ref() != Some(&frame) {
            self.items.clear();
            self.frame = Some(frame);
        }
        self.items.resize(count, None);
    }

    /// The item as drawn before, or as `draw` makes it now.
    pub(super) fn get(&mut self, index: usize, item: &TranscriptItem, draw: impl FnOnce() -> Vec<Block>) -> Drawn {
        let state = settled(item);
        if let (Some(state), Some(Some(drawn))) = (state, self.items.get(index))
            && drawn.state == state
        {
            return drawn.clone();
        }
        let blocks = draw();
        let drawn = Drawn {
            state: state.unwrap_or(ItemState {
                kind: 0,
                length: 0,
                flag: false,
            }),
            height: blocks.iter().map(Block::height).sum(),
            blocks: Rc::new(blocks),
        };
        if let (Some(_), Some(slot)) = (state, self.items.get_mut(index)) {
            *slot = Some(drawn.clone());
        }
        drawn
    }
}

/// The state of an item that holds still. `None` for one that moves, such as a running command.
fn settled(item: &TranscriptItem) -> Option<ItemState> {
    let state = |kind, length, flag| Some(ItemState { kind, length, flag });
    match item {
        TranscriptItem::User { text, steer, .. } => state(1, text.len(), *steer),
        TranscriptItem::Thinking {
            text,
            ended_ms: Some(_),
            open,
            ..
        } => state(2, text.len(), *open),
        TranscriptItem::Reply { text, .. } => state(3, text.len(), false),
        TranscriptItem::Tool {
            output: Some(output),
            failed,
            ..
        } => state(4, output.len(), *failed),
        TranscriptItem::Notice { text, .. } => state(5, text.len(), false),
        TranscriptItem::Error { message, retryable } => state(6, message.len(), *retryable),
        TranscriptItem::TurnEnd { .. } => state(7, 0, false),
        TranscriptItem::Thinking { ended_ms: None, .. } | TranscriptItem::Tool { output: None, .. } => None,
    }
}
