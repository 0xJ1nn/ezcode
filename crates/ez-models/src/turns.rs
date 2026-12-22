//! Joins messages into turns, for providers that take one entry per speaker in turn.

use serde_json::{Value, json};

/// Adds `parts` to the last turn when `role` wrote it, and as a new turn otherwise. `key` names its list.
pub(crate) fn add_turn(turns: &mut Vec<Value>, role: &str, key: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    if let Some(last) = turns.last_mut()
        && last["role"] == role
        && let Some(list) = last[key].as_array_mut()
    {
        list.extend(parts);
        return;
    }
    turns.push(json!({ "role": role, key: parts }));
}
