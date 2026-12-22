//! Carries a question to the screen and the user's answer back to the turn that waits for it.

use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{ApprovalGate, ApprovalReply, Question};
use ez_tui::UiUpdate;
use ez_tui::store::PendingApproval;
use tokio::sync::{mpsc, oneshot};

/// One session's open question.
#[derive(Clone)]
pub(super) struct Answers {
    session_id: String,
    updates: mpsc::UnboundedSender<UiUpdate>,
    waiting: Arc<Mutex<Option<oneshot::Sender<ApprovalReply>>>>,
}

impl Answers {
    pub(super) fn new(session_id: String, updates: mpsc::UnboundedSender<UiUpdate>) -> Self {
        Self {
            session_id,
            updates,
            waiting: Arc::default(),
        }
    }

    /// Hands the answer to the turn that asked. Without an open question it is dropped.
    pub(super) fn give(&self, reply: ApprovalReply) {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(waiting) = waiting {
            let _ = waiting.send(reply);
        }
    }
}

impl ApprovalGate for Answers {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        let (sender, receiver) = oneshot::channel();
        *self.waiting.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
        let ask = PendingApproval {
            question: question.clone(),
            open: false,
        };
        let _ = self.updates.send(UiUpdate::Ask(self.session_id.clone(), ask));
        receiver.await.unwrap_or(ApprovalReply::Deny)
    }
}
