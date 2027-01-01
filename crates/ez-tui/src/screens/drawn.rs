//! Remembers how finished transcript items look, so a long session draws as fast as a short one.

use std::rc::Rc;

use ez_protocol::{Look, PlanState, StyleChoices, TranscriptMode};

use crate::kit::Block;
use crate::store::TranscriptItem;

/// Everything outside an item that changes how it looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Frame {
    pub width: usize,
    pub look: Look,
    pub timestamps: bool,
    pub transcript: TranscriptMode,
    pub expand_all: bool,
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
    flags: u8,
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
    pub(super) fn get(
        &mut self,
        index: usize,
        item: &TranscriptItem,
        last: bool,
        draw: impl FnOnce() -> Vec<Block>,
    ) -> Drawn {
        let state = settled(item, last);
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
                flags: 0,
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
///
/// `last` marks the end of the last turn, which offers more than the ones before it.
fn settled(item: &TranscriptItem, last: bool) -> Option<ItemState> {
    let state = |kind, length, one: bool, two: bool| {
        let flags = u8::from(one) | u8::from(two) << 1;
        Some(ItemState { kind, length, flags })
    };
    match item {
        TranscriptItem::User { text, steer, .. } => state(1, text.len(), *steer, false),
        TranscriptItem::Thinking {
            text,
            ended_ms: Some(_),
            open,
            ..
        } => state(2, text.len(), *open, false),
        TranscriptItem::Reply { text, .. } => state(3, text.len(), false, false),
        TranscriptItem::Tool {
            output: Some(output),
            failed,
            open,
            ..
        } => state(4, output.len(), *failed, *open),
        TranscriptItem::Notice { text, .. } => state(5, text.len(), false, false),
        TranscriptItem::TurnEnd { .. } => state(7, 0, last, false),
        TranscriptItem::Error { message, retryable } => state(6, message.len(), *retryable, false),
        TranscriptItem::Plan { plan, state: now, .. } => {
            let accepted = matches!(now, PlanState::Accepted { .. });
            state(8, plan.say.len(), accepted, *now == PlanState::PutAway)
        }
        TranscriptItem::Building { .. } => state(9, 0, false, false),
        TranscriptItem::Todo { .. } => None,
        TranscriptItem::Thinking { ended_ms: None, .. } | TranscriptItem::Tool { output: None, .. } => None,
    }
}
