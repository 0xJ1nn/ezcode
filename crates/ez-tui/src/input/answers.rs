//! One-letter answers to what the session last asked, sent with Enter like any other text.
//!
//! A letter alone never acts: it may be the first of a sentence.

use ez_protocol::{ApprovalReply, PermissionMode, SessionAction};

use crate::commands::CommandId;
use crate::store::{AppState, TranscriptItem};

/// Takes `text` as an answer when the session is waiting for one, and says whether it did.
pub(super) fn answer(state: &mut AppState, text: &str) -> bool {
    if state.view.pending_approval.is_some() {
        // Anything longer than a letter is what the user wants instead, and goes to the model.
        if !choose(state, text) {
            reply(state, ApprovalReply::Reply(text.to_owned()));
        }
        return true;
    }
    if state.view.open_plan().is_some() && take_plan(state, text) {
        return true;
    }
    let failed = matches!(last_event(state), Some(TranscriptItem::Error { retryable: true, .. }));
    match text {
        "r" if failed => state.tell(SessionAction::Retry),
        "m" if failed => state.run_command(CommandId::Models),
        _ => return false,
    }
    true
}

/// Does what a key under the open plan stands for, typed or clicked, and says whether it stands for something.
pub(super) fn take_plan(state: &mut AppState, key: &str) -> bool {
    match key {
        "y" => state.build_plan(PermissionMode::Build),
        "a" => state.build_plan(PermissionMode::Auto),
        "e" => {
            // The letter itself is what the prompt holds so far.
            if state.view.input.trim() == key {
                state.clear_input();
            }
            state.edit_plan();
        }
        _ => return false,
    }
    true
}

/// Applies one of the letters on the open question, typed or clicked.
pub(super) fn choose(state: &mut AppState, letter: &str) -> bool {
    let Some(ask) = &mut state.view.pending_approval else {
        return false;
    };
    match letter {
        "y" => reply(state, ApprovalReply::AllowOnce),
        "a" if ask.question.untrusted => {
            state.toast = Some((
                "always is off here".to_owned(),
                Some("y allows it once, n says no".to_owned()),
                true,
            ));
        }
        "a" => reply(state, ApprovalReply::AllowAlways),
        "n" => reply(state, ApprovalReply::Deny),
        "d" => ask.open = !ask.open,
        _ => return false,
    }
    true
}

fn reply(state: &mut AppState, reply: ApprovalReply) {
    let now = state.tick_ms;
    if let Some(asked) = state.view.close_approval(now) {
        state.tell(SessionAction::Approve(asked.number, reply));
    }
}

/// The last thing that happened, past the token line that closes a turn.
fn last_event(state: &AppState) -> Option<&TranscriptItem> {
    state
        .view
        .transcript
        .iter()
        .rev()
        .find(|item| !matches!(item, TranscriptItem::TurnEnd { .. }))
}
