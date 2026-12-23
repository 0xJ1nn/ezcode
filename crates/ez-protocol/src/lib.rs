//! The contracts every ezCODE surface shares: the events a session publishes.

#![forbid(unsafe_code)]

pub mod event;
pub mod image;
pub mod parse;

pub use event::{ChangedFile, Event, FileKind, MemberState, ModelId, TokenUsage, ToolResult};
pub use image::{Image, ImageType};
pub use parse::{ParseError, parse_event};

/// The JSON Schema for [`Event`], as written to `schema/event.json`.
pub fn event_schema_json() -> Result<String, serde_json::Error> {
    let schema = schemars::schema_for!(Event);
    let mut json = serde_json::to_string_pretty(&schema)?;
    json.push('\n');
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::event_schema_json;

    #[test]
    fn the_schema_matches_the_checked_in_file() {
        assert_eq!(
            event_schema_json().map_err(|error| error.to_string()),
            Ok(include_str!("../schema/event.json").to_owned()),
            "crates/ez-protocol/schema/event.json is stale; run `cargo xtask schema`"
        );
    }
}
