//! What a user can set, and one change to it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::effort::Effort;
use crate::event::ModelId;
use crate::hooks::Hooks;
use crate::mcp::McpServer;
use crate::styles::StyleChoices;

/// Visual theme selection for the terminal UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// Dark Void theme (default).
    #[default]
    Void,
    /// Light Paper theme.
    Paper,
    /// Black and white, hues on marks only.
    Mono,
    /// Terminal's own 16-colour ANSI palette.
    Term16,
}

/// Loader motion intensity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// Live stage object and spinner glyphs animate.
    #[default]
    Full,
    /// Spinner glyphs animate while the stage object stays still.
    Calm,
    /// Text status only; no animation.
    Off,
}

/// What a session may do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Reads, searches and asks, and writes a plan. Changes nothing until the user takes the plan.
    Plan,
    /// Asks before every change and every command.
    Ask,
    /// Edits files inside the project and runs commands in the sandbox. Asks before a command leaves it.
    #[default]
    Build,
    /// Never asks the user. Works like Build, and the model checks what Build would ask about.
    Auto,
    /// Never asks and checks nothing. Commands have all the rights of the user. Deny rules still refuse.
    Bypass,
}

/// What Enter does with a message while a turn runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WhileWorking {
    /// It waits for the turn to end.
    #[default]
    Queue,
    /// The running turn reads it before its next step.
    Steer,
}

/// How tool calls and reasoning are shown in the active chat transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptMode {
    /// Consecutive tool calls collapse into one summary row with a count until expanded.
    #[default]
    Compact,
    /// Each tool call renders individually with concise output.
    Detailed,
    /// Tool calls, full outputs, and thinking stay expanded.
    Verbose,
}

/// A setting and its new value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setting {
    /// Colour theme.
    Look(Look),
    /// How much moves.
    Motion(Motion),
    /// Mouse reporting.
    Mouse(bool),
    /// Timestamps on transcript steps.
    Timestamps(bool),
    /// How tool calls and details appear in the active chat.
    Transcript(TranscriptMode),
    /// The permission mode sessions start in.
    Mode(PermissionMode),
    /// Whether commands run in the sandbox.
    Sandbox(bool),
    /// The model sessions start with.
    Model(ModelId),
    /// How hard the model thinks.
    Effort(Effort),
    /// How each element is drawn.
    Styles(StyleChoices),
    /// What Enter does with a message while a turn runs.
    WhileWorking(WhileWorking),
    /// Whether setup has been finished.
    Onboarded(bool),
    /// The address of one provider, saved under `providers.<name>.base_url`.
    ProviderBaseUrl {
        /// Provider identifier.
        provider: String,
        /// Address of the provider's endpoint.
        base_url: String,
    },
    /// One MCP server, saved under `mcp.<name>`.
    McpServer {
        /// Its name.
        name: String,
        /// How it is reached. `None` removes it.
        server: Option<McpServer>,
    },
    /// All hooks of the user.
    Hooks(Hooks),
}
