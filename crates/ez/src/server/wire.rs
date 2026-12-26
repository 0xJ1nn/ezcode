//! What goes over the socket: one JSON value a line.
//!
//! [`Hello`] and [`Welcome`] never change, so any two versions of ez can at least greet each other. The
//! rest may, together with [`WIRE`].

use std::path::PathBuf;

use ez_tui::{UiAction, UiUpdate};
use serde::{Deserialize, Serialize};

/// Goes up with every change to what is sent after the greeting.
pub(crate) const WIRE: u32 = 7;

/// The first line of whoever connects.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Hello {
    pub(crate) wire: u32,
    /// The program that connects, and when it was written.
    pub(crate) program: PathBuf,
    pub(crate) stamp: u64,
    pub(crate) wants: Wants,
}

/// Why somebody connects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Wants {
    /// To show sessions. A line with a `Start` follows, then one action a line.
    Window,
    /// To know what the sessions do.
    Status,
    /// To end the server.
    Stop,
}

/// The server's answer to a [`Hello`].
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Welcome {
    pub(crate) wire: u32,
    pub(crate) version: String,
    pub(crate) pid: u32,
}

/// What the server tells a window.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum News {
    /// Something to draw.
    Update(UiUpdate),
    /// The list of models changed; it is in the file both sides know.
    Catalog,
    /// The server ends. Nothing is lost: what it could not do any more comes back.
    Bye {
        /// The program that takes over, when a newer one is there.
        next: Option<PathBuf>,
    },
    /// An action that came too late.
    Late(UiAction),
}

/// One value as a line.
pub(crate) fn line(value: &impl Serialize) -> std::io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    Ok(line)
}
