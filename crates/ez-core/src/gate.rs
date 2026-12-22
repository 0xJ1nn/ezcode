//! Who answers when a tool call needs the user's word.

/// User choice when prompted for permission on a tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalReply {
    /// Run this call once.
    AllowOnce,
    /// Allow this pattern in future calls and run now.
    AllowAlways,
    /// Refuse the call and tell the model why.
    Deny,
}

/// Callback invoked whenever policy returns `Decision::Ask`.
pub trait ApprovalGate: Send + Sync {
    /// Requests a decision from the active surface (`ez-tui` prompt or CLI flag).
    fn approve(&self, summary: &str, untrusted: bool) -> impl std::future::Future<Output = ApprovalReply> + Send;
}

/// Default gate that automatically denies any action needing approval (used in headless mode).
#[derive(Debug, Default, Clone, Copy)]
pub struct DenyAllGate;

impl ApprovalGate for DenyAllGate {
    async fn approve(&self, _summary: &str, _untrusted: bool) -> ApprovalReply {
        ApprovalReply::Deny
    }
}

/// Gate that allows non-untrusted actions once (used when the user passes `--yes` or in tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowTrustedGate;

impl ApprovalGate for AllowTrustedGate {
    async fn approve(&self, _summary: &str, untrusted: bool) -> ApprovalReply {
        if untrusted {
            ApprovalReply::Deny
        } else {
            ApprovalReply::AllowOnce
        }
    }
}
