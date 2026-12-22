//! Where a command in the sandbox asks whether it may reach a site, while the turn waits for the command.

use tokio::sync::{mpsc, oneshot};

/// A site a command wants to reach, and where the answer goes.
pub(crate) struct SiteRequest {
    /// The site, such as `registry.npmjs.org`.
    pub site: String,
    /// Takes the answer.
    pub answer: oneshot::Sender<bool>,
}

/// Asks the turn about sites. A copy can go anywhere the command does.
#[derive(Debug, Clone)]
pub struct SiteDesk(mpsc::UnboundedSender<SiteRequest>);

impl SiteDesk {
    /// A desk, and where its questions come in.
    pub(crate) fn open() -> (Self, mpsc::UnboundedReceiver<SiteRequest>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (Self(sender), receiver)
    }

    /// A desk nobody sits at: every answer is no.
    pub fn closed() -> Self {
        Self::open().0
    }

    /// Whether the command may reach `site`. No, when nobody answers any more.
    pub async fn ask(&self, site: String) -> bool {
        let (answer, answered) = oneshot::channel();
        self.0.send(SiteRequest { site, answer }).is_ok() && answered.await.unwrap_or(false)
    }
}
