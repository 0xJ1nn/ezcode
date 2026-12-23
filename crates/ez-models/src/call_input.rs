//! Reads the arguments a model wrote for a tool call.

use serde_json::{Value, json};

/// The key that holds arguments no parser could read, so the call can be refused and the model told.
pub const UNREADABLE: &str = "unreadable_arguments";

/// Parses a call's arguments. Text that is not a JSON object is kept under [`UNREADABLE`], because
/// failing the whole turn over one bad call would leave the model no chance to correct it.
pub(crate) fn call_input(raw: &str) -> Value {
    let raw = raw.trim();
    if raw.is_empty() {
        return json!({});
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(input) if input.is_object() => input,
        Ok(_) | Err(_) => json!({ UNREADABLE: raw }),
    }
}

#[cfg(test)]
mod tests {
    use super::{UNREADABLE, call_input};
    use serde_json::json;

    #[test]
    fn arguments_parse_or_are_kept_as_written() {
        assert_eq!(call_input(" "), json!({}));
        assert_eq!(call_input(r#"{"path":"a.rs"}"#), json!({ "path": "a.rs" }));
        assert_eq!(call_input(r#"{"path":"#), json!({ UNREADABLE: r#"{"path":"# }));
        assert_eq!(call_input("[1]"), json!({ UNREADABLE: "[1]" }));
    }
}
