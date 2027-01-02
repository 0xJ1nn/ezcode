//! What a window asks the server to do.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::desktop_views::{CrewAsk, LooksAsk, WidgetsAsk};
use crate::effort::Effort;
use crate::event::ModelId;
use crate::hooks_view::HooksAsk;
use crate::mcp_view::McpAsk;
use crate::plan_mode::Plan;
use crate::question::ApprovalReply;
use crate::settings::{PermissionMode, Setting};
use crate::skills_view::SkillsAsk;

/// Something the user wants done outside the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiAction {
    /// Something for one session, by its id. The first one starts the session.
    Session(String, SessionAction),
    /// Work in this folder in the session with this id, which has not begun yet.
    Begin(String, PathBuf),
    /// Open a saved session.
    Open(String),
    /// Stop working on a session whose tab was closed.
    Close(String),
    /// What is written in the prompt of a session and not sent yet.
    Draft(String, String),
    /// Apply settings now and keep them in the user's config file.
    Save(Vec<Setting>),
    /// Store a provider API key in the OS keychain.
    SaveKey {
        /// Provider identifier.
        provider: String,
        /// Secret key text.
        key: String,
    },
    /// Start browser OAuth sign-in for a provider directly from the UI.
    OAuthLogin {
        /// Provider identifier (for example `openai`).
        provider: String,
    },
    /// Force-refresh the model catalog from upstream immediately.
    RefreshModels,
    /// Ask a provider whether it takes a key, before the key is saved.
    CheckKey {
        /// Tells this check from the ones before it.
        number: u64,
        /// Provider identifier.
        provider: String,
        /// Where it answers, when the user has just written that and it is not saved yet.
        address: Option<String>,
        /// Secret key text.
        key: String,
    },
    /// Open a page in the browser.
    OpenPage(String),
    /// Copy a saved session into a new one.
    ForkSession(String),
    /// Delete a saved session.
    DeleteSession(String),
    /// Put text on the clipboard.
    Copy(String),
    /// Name the image on the clipboard in the prompt.
    PasteImage,
    /// Refresh terminal, config, tool, and key diagnostics.
    RerunDoctor,
    /// Something about the MCP servers of this folder.
    Mcp(PathBuf, McpAsk),
    /// Something about the hooks of this folder.
    Hooks(PathBuf, HooksAsk),
    /// Something about the skills of this folder.
    Skills(PathBuf, SkillsAsk),
    /// Something about the crew members of this folder.
    Crew(PathBuf, CrewAsk),
    /// Something about the look packs of this folder.
    Looks(PathBuf, LooksAsk),
    /// Something about the widgets of this folder.
    Widgets(PathBuf, WidgetsAsk),
}

/// Something the user wants one session to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionAction {
    /// Send a message.
    Prompt(String),
    /// Have the running turn read this before its next step.
    Steer(String),
    /// Stop the step the turn is in and have it read this at once.
    SteerNow(String),
    /// Send this once the turn has ended.
    Queue(String),
    /// Forget a message that waits for the turn to end.
    Unqueue(String),
    /// Run a command the user typed, for the model to see.
    Run(String),
    /// List the project's files.
    ListFiles,
    /// Look back at the commits of the project's branch.
    ListCommits,
    /// Work out what the session and the last days cost.
    ReadSpend,
    /// Answer the question with this number.
    Approve(u64, ApprovalReply),
    /// Try the failed turn again, without sending anything new.
    Retry,
    /// Ask the provider again at once, while the session waits to do so by itself.
    TryNow,
    /// Stop the running turn.
    Cancel,
    /// Stop the running turn and forget everything that waits for its end.
    StopAll,
    /// Work out what the session changed, file by file.
    ListChanges,
    /// Work out what going back to each turn would do.
    ListRewind,
    /// Go back to the end of a turn, files and conversation.
    RewindTo(u64),
    /// Talk to another model from the next request on.
    SwitchModel(ModelId),
    /// Change what is asked about, from the next tool call on.
    SetMode(PermissionMode),
    /// Turn the sandbox for commands on or off, from the next tool call on.
    SetSandbox(bool),
    /// Change how hard the model thinks, from its next step on.
    SetEffort(Effort),
    /// Replace the conversation with a summary of it.
    Compact,
    /// Have the model do the plan with this id, in the mode the session is in.
    BuildPlan(String),
    /// Change what the open plan with this id says.
    EditPlan(String, Plan),
    /// Put the open plan with this id away. Nothing of it is done.
    PutPlanAway(String),
    /// Open the plan with this id again.
    ShowPlan(String),
}

impl SessionAction {
    /// What a message starts when nothing runs: a turn, or a command when it begins with `!`.
    pub fn from_message(text: String) -> Self {
        match own_command(&text) {
            Some(command) => Self::Run(command.to_owned()),
            None => Self::Prompt(text),
        }
    }
}

/// The command in a message that begins with `!`.
pub fn own_command(text: &str) -> Option<&str> {
    let command = text.strip_prefix('!')?.trim();
    (!command.is_empty()).then_some(command)
}
