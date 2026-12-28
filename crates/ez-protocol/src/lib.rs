//! The contracts every ezCODE surface shares: the events a session publishes, and what a user can set.

#![forbid(unsafe_code)]

pub mod api_format;
pub mod effort;
pub mod event;
pub mod image;
pub mod key_check;
pub mod model_list;
pub mod parse;
pub mod provider_config;
pub mod question;
pub mod settings;
pub mod styles;

pub use api_format::ApiFormat;
pub use effort::{Effort, Thinking, Thinks};
pub use event::{ChangedFile, Event, FileKind, MemberState, ModelId, TokenUsage, ToolResult};
pub use image::{Image, ImageType};
pub use key_check::KeyCheck;
pub use model_list::{ModelEntry, ModelList, ProviderEntry};
pub use parse::{ParseError, parse_event};
pub use provider_config::{ProviderConfig, ProviderModelConfig};
pub use question::{ApprovalReply, Question};
pub use settings::{Look, Motion, PermissionMode, Setting, WhileWorking};
pub use styles::{BarStyle, StyleChoices, TabsStyle, ThinkingStyle, TokensStyle, ToolsStyle};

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
