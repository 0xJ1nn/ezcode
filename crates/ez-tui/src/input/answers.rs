//! One-letter answers to what the session last asked, sent with Enter like any other text.
//!
//! A letter alone never acts: it may be the first of a sentence.

use crate::commands::CommandId;
use crate::store::{AppState, TranscriptItem, UiAction};

/// Takes `text` as an answer when the session is waiting for one, and says whether it did.
pub(super) fn answer(state: &mut AppState, text: &str) -> bool {
    let failed = matches!(last_event(state), Some(TranscriptItem::Error { retryable: true, .. }));
    match text {
        "r" if failed => state.push_action(UiAction::Retry),
        "m" if failed => state.run_command(CommandId::Models),
        _ => return false,
    }
    true
}

/// The last thing that happened, past the token line that closes a turn.
fn last_event(state: &AppState) -> Option<&TranscriptItem> {
    state
        .transcript
        .iter()
        .rev()
        .find(|item| !matches!(item, TranscriptItem::TurnEnd { .. }))
}
