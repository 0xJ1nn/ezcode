//! What the terminal hears.

use ez_protocol::{KeyCheck, UiUpdate};

/// News from the server, or from the process of this window. The second kind never goes over the socket.
#[derive(Debug, Clone)]
pub enum WindowUpdate {
    /// Said by the server.
    Server(UiUpdate),
    /// The image on the clipboard, saved to this file.
    PastedImage(String),
    /// Whether a background server runs the sessions.
    Background(bool),
    /// Refreshed `ez doctor` rows. They are about this terminal.
    DoctorRows(Vec<(String, String, &'static str, String)>),
    /// What a provider said about the key of the check with this number.
    KeyChecked(u64, KeyCheck),
}

impl From<UiUpdate> for WindowUpdate {
    fn from(update: UiUpdate) -> Self {
        Self::Server(update)
    }
}
