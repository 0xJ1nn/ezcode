//! What the work costs, as a window shows it.

use serde::{Deserialize, Serialize};

/// What a session cost, and what each of the last days did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spend {
    /// The session, from its beginning.
    pub session: Cost,
    /// Every session of a day together, the oldest day first. The last one is today.
    pub days: Vec<Cost>,
}

/// A sum at the prices of the model list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cost {
    /// Millionths of a dollar.
    pub micro_usd: u64,
    /// Whether tokens are missing in it, because nobody knows the price of their model.
    pub partly: bool,
}
