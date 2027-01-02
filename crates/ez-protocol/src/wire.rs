//! What goes over the socket: one JSON value a line.
//!
//! [`Hello`] and [`Welcome`] never change, so any two versions of ez can at least greet each other. The
//! rest may, together with [`WIRE`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::action::UiAction;
use crate::update::UiUpdate;

/// Goes up with every change to what is sent after the greeting.
pub const WIRE: u32 = 30;

/// The first line of whoever connects.
#[derive(Debug, Serialize, Deserialize)]
pub struct Hello {
    /// The format it speaks: its [`WIRE`].
    pub wire: u32,
    /// The program that connects.
    pub program: PathBuf,
    /// When that program was written, in milliseconds since 1970.
    pub stamp: u64,
    /// What it is here for.
    pub wants: Wants,
}

/// Why somebody connects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wants {
    /// To show sessions. A line with a `Start` follows, then one action a line.
    Window,
    /// To know what the sessions do.
    Status,
    /// To end the server.
    Stop,
    /// To start remote pairing, list paired devices, or revoke one.
    Pair,
}

/// The server's answer to a [`Hello`].
#[derive(Debug, Serialize, Deserialize)]
pub struct Welcome {
    /// The format the server speaks.
    pub wire: u32,
    /// The version of ez it is.
    pub version: String,
    /// Its process.
    pub pid: u32,
}

/// What the server tells a window.
#[derive(Debug, Serialize, Deserialize)]
pub enum News {
    /// Something to draw.
    Update(UiUpdate),
    /// The server ends. Nothing is lost: what it could not do any more comes back.
    Bye {
        /// The program that takes over, when a newer one is there.
        next: Option<PathBuf>,
    },
    /// An action that came too late.
    Late(UiAction),
}

/// One value as a line.
pub fn line(value: &impl Serialize) -> std::io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    Ok(line)
}
