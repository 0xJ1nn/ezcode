//! What the server tells a window.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::commits::Commits;
use crate::config::Config;
use crate::desktop_views::{CrewNews, LooksNews, WidgetsNews};
use crate::event::Event;
use crate::file_diff::FileDiff;
use crate::hooks_view::HooksHere;
use crate::key_check::KeyCheck;
use crate::mcp_view::McpNews;
use crate::model_list::ModelList;
use crate::question::PendingApproval;
use crate::rewind::RewindPoint;
use crate::saved_session::SavedSession;
use crate::settings::PermissionMode;
use crate::skills_view::SkillsNews;
use crate::spend::Spend;
use crate::start::Doing;

/// Where a session stands, beyond what its events say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    /// How long the running turn has taken so far. `None` when no turn runs.
    pub turn_ms: Option<u64>,
    /// The question it waits on.
    pub ask: Option<PendingApproval>,
    /// Messages that go when the turn ends.
    pub queue: Vec<String>,
    /// What it may do without asking.
    pub mode: PermissionMode,
    /// What was being written for it.
    pub draft: String,
}

/// News from the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UiUpdate {
    /// Something happened in a session.
    Event(Event),
    /// The session with this id waits for an answer.
    Ask(String, PendingApproval),
    /// The open question of the session with this id was answered, or no longer matters.
    Answered(String),
    /// The messages that go when the turn of the session with this id ends.
    Queue(String, Vec<String>),
    /// What the session with this id may do without asking.
    Mode(String, PermissionMode),
    /// Sessions of this folder that went on after their window was closed.
    Left(Vec<String>),
    /// A line for the transcript of the session with this id.
    Notice(String, String),
    /// The session with this id could not be opened; close its tab.
    CloseTab(String),
    /// What the session with this id changed.
    Changes(String, Vec<FileDiff>),
    /// The files of the project the session with this id works in.
    ProjectFiles(String, Vec<String>),
    /// The commits of the branch the session with this id works on.
    Commits(String, Commits),
    /// What a session and the last days cost.
    Spend(String, Spend),
    /// The skills the user can name, as `/name` and what each is for: those of the session with this id, or
    /// those of the folder new sessions start in.
    Skills(Option<String>, Vec<(String, String)>),
    /// A message the session with this id could not send.
    GiveBack(String, String),
    /// The session with this id needs a key for its provider, or first an address.
    NoKey {
        /// The session's id.
        session_id: String,
        /// The provider it cannot reach yet.
        provider: String,
        /// The same, as the session says it when there is no place to ask for the key.
        message: String,
    },
    /// A copy of a session was made, with this id.
    Forked(String),
    /// The branch the session with this id works on.
    Branch(String, Option<String>),
    /// The turns the session with this id can go back to, oldest first.
    RewindPoints(String, Vec<RewindPoint>),
    /// A session was opened; these are its events so far.
    Replay {
        /// The session's id.
        session_id: String,
        /// Its events, oldest first.
        events: Vec<Event>,
        /// Where it stands now.
        standing: Standing,
    },
    /// The saved sessions, the last used first.
    Sessions(Vec<SavedSession>),
    /// What the sessions the server holds are doing: all of them, each time one changes.
    Doing(Vec<Doing>),
    /// The settings, for a window that does not read the files itself.
    Settings(Box<Config>),
    /// The models and providers there are.
    Models(ModelList),
    /// The list of models could not be loaded, for this reason, and there is no older one.
    NoModelList(String),
    /// The providers that can be used, for a window that does not look for keys itself: those with a key, those
    /// with a server that answers, and the one in the settings.
    Usable(Vec<String>),
    /// What the provider said about a key, with the number of the check.
    KeyChecked(u64, KeyCheck),
    /// A key was put into the keychain, or could not be.
    KeySaved {
        /// The provider the key is for.
        provider: String,
        /// Why it is not there, when it is not.
        failed: Option<String>,
    },
    /// News of the MCP servers of this folder, for a window that asked.
    Mcp(PathBuf, McpNews),
    /// The hooks of this folder, for a window that asked.
    Hooks(PathBuf, Box<HooksHere>),
    /// News of the skills of this folder, for a window that asked.
    SkillsOf(PathBuf, SkillsNews),
    /// News of the crew members of this folder, for a window that asked.
    Crew(PathBuf, CrewNews),
    /// News of the look packs of this folder, for a window that asked.
    Looks(PathBuf, LooksNews),
    /// News of the widgets of this folder, for a window that asked.
    Widgets(PathBuf, WidgetsNews),
    /// Top-right toast banner.
    Toast {
        /// Short toast headline.
        text: String,
        /// Optional second line of context.
        sub: Option<String>,
        /// True when displaying an error.
        error: bool,
    },
}
