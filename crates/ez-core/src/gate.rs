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

    /// Whether `approve` waits for the user's answer. A gate that decides by itself returns false.
    fn asks_user(&self) -> bool {
        true
    }

    /// What the model is told when this gate refused an action on `target`.
    fn denial(&self, target: &str) -> String {
        format!("the user said no to {target}")
    }
}

/// Default gate that automatically denies any action needing approval (used in headless mode).
#[derive(Debug, Default, Clone, Copy)]
pub struct DenyAllGate;

impl ApprovalGate for DenyAllGate {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        ApprovalReply::Deny
    }

    fn asks_user(&self) -> bool {
        false
    }

    fn denial(&self, target: &str) -> String {
        format!(
            "not run: headless mode cannot ask for approval (pass --yes or --auto-approve to allow trusted actions): {target}"
        )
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

    fn asks_user(&self) -> bool {
        false
    }

    fn denial(&self, target: &str) -> String {
        format!("not run: the user must approve {target} (untrusted after a web page or protected path)")
    }
}

#[cfg(test)]
mod tests {
    use super::{AllowTrustedGate, ApprovalGate, DenyAllGate};

    #[test]
    fn a_gate_that_decides_by_itself_does_not_claim_the_user_answered() {
        assert!(!DenyAllGate.asks_user());
        assert!(!AllowTrustedGate.asks_user());
        let blind = DenyAllGate.denial("npm install");
        assert!(blind.contains("headless mode cannot ask for approval"), "{blind}");
        assert!(blind.contains("npm install") && blind.contains("--yes"), "{blind}");
        let untrusted = AllowTrustedGate.denial("read .env");
        assert!(untrusted.contains("the user must approve"), "{untrusted}");
        assert!(
            untrusted.contains("read .env") && untrusted.contains("untrusted"),
            "{untrusted}"
        );
    }
}
