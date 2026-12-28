//! What a provider says about a key.

use serde::{Deserialize, Serialize};

/// What a provider says about a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyCheck {
    /// It takes the key.
    Works,
    /// It does not, with this HTTP status.
    Refused(u16),
    /// It shows the same to anyone, so only a message can tell.
    Open,
    /// It could not be asked, for this reason.
    Unknown(String),
}
