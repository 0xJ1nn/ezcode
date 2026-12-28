//! How a turn ends: done, stopped or failed, with a result for every call.

use ez_protocol::{ErrorCause, Event, MemberState};
use tokio_util::sync::CancellationToken;

use crate::history::{STOPPED, answer_open_calls, open_calls};
use crate::session::Session;
use crate::turn::{TurnEnd, refused};

impl Session {
    /// Ends a turn in which the model has nothing more to do. `None` when the user or a hook keeps it going.
    pub(crate) async fn end_turn(
        &mut self,
        kept_going: &mut bool,
        said: &[String],
        cancel: &CancellationToken,
    ) -> Option<TurnEnd> {
        if self.read_notes().await {
            return None;
        }
        let last = said.last().map_or("", String::as_str);
        if self.hear_stop(*kept_going, last, cancel).await {
            *kept_going = true;
            return None;
        }
        if cancel.is_cancelled() {
            return Some(self.stop_turn().await);
        }
        self.emit_status(MemberState::Idle);
        Some(TurnEnd::Done(said.join("\n\n")))
    }

    /// Ends a turn a crash left open: every call without a result gets one, and the turn closes.
    pub(crate) fn repair_cut_off(&mut self) {
        if !std::mem::take(&mut self.cut_off) {
            return;
        }
        for call_id in open_calls(&self.record) {
            self.emit(Event::ToolResultEvent {
                session_id: self.id.clone(),
                call_id,
                result: refused(STOPPED.to_owned()),
            });
        }
        self.emit_status(MemberState::Idle);
    }

    /// Gives every call that did not run a result that says so.
    pub(crate) fn close_open_calls(&mut self) {
        for call_id in answer_open_calls(&mut self.messages) {
            self.emit(Event::ToolResultEvent {
                session_id: self.id.clone(),
                call_id,
                result: refused(STOPPED.to_owned()),
            });
        }
    }

    pub(crate) async fn stop_turn(&mut self) -> TurnEnd {
        self.close_open_calls();
        // A note nobody read yet is still part of what the user said.
        self.read_notes().await;
        self.emit(Event::TurnStopped {
            session_id: self.id.clone(),
        });
        self.emit_status(MemberState::Idle);
        TurnEnd::Stopped
    }

    pub(crate) fn fail_turn(
        &mut self,
        message: String,
        retryable: bool,
        retry_after_ms: Option<u64>,
        cause: ErrorCause,
    ) -> TurnEnd {
        self.emit(Event::SessionError {
            session_id: self.id.clone(),
            message: message.clone(),
            retryable,
            retry_after_ms,
            cause,
        });
        self.emit_status(MemberState::Idle);
        TurnEnd::Failed(message)
    }
}
