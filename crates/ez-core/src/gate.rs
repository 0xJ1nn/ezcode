//! Who answers when a tool call needs the user's word.

use serde::{Deserialize, Serialize};

use crate::question::Question;

/// User choice when prompted for permission on a tool call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalReply {
    /// Run this call once.
    AllowOnce,
    /// Run this call, and allow exactly the same one until the turn ends.
    AllowAlways,
    /// Refuse the call and tell the model why.
    Deny,
    /// Refuse the call and tell the model what the user wrote instead.
    Reply(String),
    /// The mode changed while the question was open, so what the new one says counts.
    Recheck,
}

/// Callback invoked whenever policy returns `Decision::Ask`.
pub trait ApprovalGate: Send + Sync {
    /// Requests a decision from the active surface (`ez-tui` prompt or CLI flag).
    fn approve(&self, question: &Question) -> impl std::future::Future<Output = ApprovalReply> + Send;
}

/// Default gate that automatically denies any action needing approval (used in headless mode).
#[derive(Debug, Default, Clone, Copy)]
pub struct DenyAllGate;

impl ApprovalGate for DenyAllGate {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        ApprovalReply::Deny
    }
}

/// Gate that allows non-untrusted actions once (used when the user passes `--yes` or in tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowTrustedGate;

impl ApprovalGate for AllowTrustedGate {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        if question.untrusted {
            ApprovalReply::Deny
        } else {
            ApprovalReply::AllowOnce
        }
    }
}
