//! The contracts every ezCODE surface shares: the events a session publishes, what a
//! window and the server tell each other, and what a user can set.

#![forbid(unsafe_code)]

pub mod action;
pub mod api_format;
pub mod commits;
mod config;
pub mod crew_wire;
pub mod desktop_views;
pub mod effort;
pub mod environment;
mod error_cause;
pub mod event;
pub mod file_diff;
pub mod home;
mod hooks;
mod hooks_view;
pub mod image;
pub mod key_check;
mod lsp;
pub mod mcp;
pub mod mcp_view;
pub mod model_list;
mod model_routes;
pub mod parse;
pub mod plan_mode;
pub mod provider_config;
pub mod question;
pub mod remote;
pub mod repository;
pub mod rewind;
pub mod saved_session;
pub mod session_id;
pub mod settings;
mod skills_view;
pub mod spend;
pub mod start;
pub mod styles;
pub mod update;
mod web_search;
pub mod wire;

pub use action::{SessionAction, UiAction, own_command};
pub use api_format::ApiFormat;
pub use commits::{Commit, Commits};
pub use config::{Config, PermissionRules};
pub use desktop_views::{
    CrewAsk, CrewChatMessageRow, CrewChatRow, CrewMeetingRow, CrewMemberDraft, CrewMemberRow, CrewNews, CrewPlace,
    CrewRoleRow, CrewScheduleRow, LookEntryRow, LookPackPlace, LookPackRow, LooksAsk, LooksNews, MeetingActionRow,
    WidgetCardRow, WidgetPart, WidgetScope, WidgetSignals, WidgetTone, WidgetsAsk, WidgetsNews,
};
pub use effort::{Effort, Thinking, Thinks};
pub use environment::{Environment, is_secret_name};
pub use error_cause::ErrorCause;
pub use event::{ChangedFile, CodeError, Event, FileKind, MemberState, ModelId, TokenUsage, ToolResult};
pub use file_diff::FileDiff;
pub use hooks::{Hook, HookGroup, HookKind, Hooks};
pub use hooks_view::{HooksAnswer, HooksAsk, HooksHere, ProjectHooks};
pub use image::{Image, ImageType};
pub use key_check::KeyCheck;
pub use lsp::{LanguageServer, Lsp};
pub use mcp::{Guests, McpServer, McpSignIn};
pub use mcp_view::{McpAsk, McpNews, McpRow, McpToolRow, ServerStatus, Source};
pub use model_list::{ModelEntry, ModelList, ProviderEntry};
pub use model_routes::{ModelName, ModelRoutes};
pub use parse::{ParseError, parse_event};
pub use plan_mode::{Plan, PlanState, PlanStep};
pub use provider_config::{AuthMode, ProviderConfig, ProviderModelConfig};
pub use question::{ApprovalReply, PendingApproval, Question};
pub use remote::{PairCommand, PairPayload, PairResponse, PairedDevice, REMOTE_WIRE, RemoteEnvelope};
pub use rewind::{FileEffect, RewindPoint};
pub use saved_session::SavedSession;
pub use session_id::new_session_id;
pub use settings::{Look, Motion, PermissionMode, Setting, TranscriptMode, WhileWorking};
pub use skills_view::{FoundSkill, SkillOrigin, SkillRow, SkillsAsk, SkillsNews, SkillsOf};
pub use spend::{Cost, Spend};
pub use start::{Doing, SessionStatus, Start};
pub use styles::{BarStyle, StyleChoices, TabsStyle, ThinkingStyle, TokensStyle, ToolsStyle};
pub use update::{Standing, UiUpdate};
pub use web_search::WebSearch;
pub use wire::{Hello, News, WIRE, Wants, Welcome, line};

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
