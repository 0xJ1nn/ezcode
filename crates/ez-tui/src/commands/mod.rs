//! Single command registry: every action owns a key, a click target, a slash name, and a palette entry.

use ez_protocol::PermissionMode;

mod filter;
pub use filter::{filter_commands, find_slash, slash_matches};

/// Logical screen groups of the help list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandGroup {
    /// Recently used commands.
    Recent,
    /// Session management commands.
    Session,
    /// Model selection and login commands.
    Models,
    /// View and navigation commands.
    View,
    /// Application settings and diagnostics.
    Ez,
}

impl CommandGroup {
    /// Short lowercase heading printed inside the list.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Session => "session",
            Self::Models => "models",
            Self::View => "view",
            Self::Ez => "ez",
        }
    }
}

/// Stable action identifier dispatched by keys, mouse hits, and the command palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandId {
    /// Navigate to Home screen.
    Home,
    /// Open Sessions manager (`^s`).
    Sessions,
    /// Start a new session (`^n`).
    NewSession,
    /// Open Rewind dialog (`esc esc`).
    Rewind,
    /// Open Model picker (`alt+p` / `F2`).
    Models,
    /// Think harder, or less hard (`alt+t`).
    Effort,
    /// Open the model list at the providers without a key.
    Login,
    /// See tokens, cache and cost.
    Usage,
    /// See what fills the context, on the same page.
    Context,
    /// Go through setup again.
    Setup,
    /// See what the session changed.
    Diff,
    /// Have the changes committed.
    Commit,
    /// Open Settings screen.
    Settings,
    /// Open the list of every command and key (`^p` / `?` / `F1`).
    Help,
    /// Check the setup, below the settings.
    Doctor,
    /// Open Find bar (`^f`).
    Find,
    /// Switch to the next open session tab (`alt+right`).
    NextTab,
    /// Switch to the previous open session tab (`alt+left`).
    PreviousTab,
    /// Close the session tab on screen (`alt+w`).
    CloseTab,
    /// Cycle permission mode (`shift+tab`).
    CycleMode,
    /// Work in one permission mode.
    SetMode(PermissionMode),
    /// Compact context transcript.
    Compact,
    /// Expand or collapse all tool calls and thinking in this session (`^o`).
    Verbose,
    /// Cycle how thinking is drawn in the transcript.
    ThinkingDisplay,
    /// Cycle compact, detailed, or verbose tool-call display.
    TranscriptMode,
    /// Quit ezCODE (`^c ^c`).
    Quit,
}

/// One registered command exposed identically via keyboard, pointer, palette, slash list and help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    /// Dispatch identifier.
    pub id: CommandId,
    /// Palette section.
    pub group: CommandGroup,
    /// Short display label.
    pub label: &'static str,
    /// Displayed key binding.
    pub key: &'static str,
    /// Click target name registered during rendering.
    pub click_target: &'static str,
    /// Slash name including the leading slash, or empty when the command has none.
    pub slash: &'static str,
    /// One-line description shown in the slash list and help.
    pub description: &'static str,
}

/// Complete v0.1 command registry.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: CommandId::Rewind,
        group: CommandGroup::Recent,
        label: "rewind to a turn",
        key: "esc esc",
        click_target: "key:rewind",
        slash: "/rewind",
        description: "undo files and chat to a turn",
    },
    CommandSpec {
        id: CommandId::Models,
        group: CommandGroup::Recent,
        label: "switch model",
        key: "alt+p",
        click_target: "header:model",
        slash: "/models",
        description: "pick a model, connect a provider",
    },
    CommandSpec {
        id: CommandId::NewSession,
        group: CommandGroup::Session,
        label: "new session",
        key: "^n",
        click_target: "rail:new",
        slash: "/new",
        description: "start a fresh session",
    },
    CommandSpec {
        id: CommandId::Sessions,
        group: CommandGroup::Session,
        label: "sessions",
        key: "^s",
        click_target: "header:folder",
        slash: "/sessions",
        description: "pick a past session",
    },
    CommandSpec {
        id: CommandId::Find,
        group: CommandGroup::Session,
        label: "find in session",
        key: "^f",
        click_target: "key:find",
        slash: "",
        description: "find in the transcript",
    },
    CommandSpec {
        id: CommandId::NextTab,
        group: CommandGroup::Session,
        label: "next tab",
        key: "alt+right",
        click_target: "tab:next",
        slash: "",
        description: "go to the next session tab",
    },
    CommandSpec {
        id: CommandId::PreviousTab,
        group: CommandGroup::Session,
        label: "previous tab",
        key: "alt+left",
        click_target: "tab:previous",
        slash: "",
        description: "go to the previous session tab",
    },
    CommandSpec {
        id: CommandId::CloseTab,
        group: CommandGroup::Session,
        label: "close tab",
        key: "alt+w",
        click_target: "tab:close",
        slash: "",
        description: "close this session tab",
    },
    CommandSpec {
        id: CommandId::Compact,
        group: CommandGroup::Session,
        label: "compact context",
        key: "alt+c",
        click_target: "ctx:compact",
        slash: "/compact",
        description: "summarise to free context",
    },
    CommandSpec {
        id: CommandId::Diff,
        group: CommandGroup::Session,
        label: "review changes",
        key: "alt+v",
        click_target: "files:diff",
        slash: "/diff",
        description: "review all changes",
    },
    CommandSpec {
        id: CommandId::Commit,
        group: CommandGroup::Session,
        label: "commit",
        key: "alt+k",
        click_target: "files:commit",
        slash: "/commit",
        description: "commit with a good message",
    },
    CommandSpec {
        id: CommandId::CycleMode,
        group: CommandGroup::Session,
        label: "cycle mode",
        key: "shift+tab",
        click_target: "header:mode",
        slash: "",
        description: "go to the next mode",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Plan),
        group: CommandGroup::Session,
        label: "plan mode",
        key: "shift+tab",
        click_target: "mode:0",
        slash: "/plan",
        description: "read and ask, change nothing",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Ask),
        group: CommandGroup::Session,
        label: "ask mode",
        key: "shift+tab",
        click_target: "mode:1",
        slash: "/ask",
        description: "ask before every change",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Build),
        group: CommandGroup::Session,
        label: "build mode",
        key: "shift+tab",
        click_target: "mode:2",
        slash: "/build",
        description: "edit, ask to leave the sandbox",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Auto),
        group: CommandGroup::Session,
        label: "auto mode",
        key: "shift+tab",
        click_target: "mode:3",
        slash: "/auto",
        description: "never ask, in a sandbox",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Bypass),
        group: CommandGroup::Session,
        label: "bypass mode",
        key: "shift+tab",
        click_target: "mode:4",
        slash: "/bypass",
        description: "never ask, no sandbox",
    },
    CommandSpec {
        id: CommandId::Effort,
        group: CommandGroup::Models,
        label: "thinking effort",
        key: "alt+t",
        click_target: "models:effort",
        slash: "/effort",
        description: "how hard the model thinks",
    },
    CommandSpec {
        id: CommandId::Login,
        group: CommandGroup::Models,
        label: "log in to a provider",
        key: "alt+l",
        click_target: "models:login",
        slash: "/login",
        description: "providers and API keys",
    },
    CommandSpec {
        id: CommandId::Usage,
        group: CommandGroup::Models,
        label: "usage",
        key: "alt+u",
        click_target: "stage:cost",
        slash: "/usage",
        description: "tokens, cache hits, cost, time",
    },
    CommandSpec {
        id: CommandId::Home,
        group: CommandGroup::View,
        label: "home",
        key: "alt+h",
        click_target: "header:logo",
        slash: "",
        description: "go back to Home",
    },
    CommandSpec {
        id: CommandId::Context,
        group: CommandGroup::View,
        label: "context",
        key: "alt+x",
        click_target: "header:ctx",
        slash: "/context",
        description: "what fills the context",
    },
    CommandSpec {
        id: CommandId::Verbose,
        group: CommandGroup::View,
        label: "expand tools",
        key: "^o",
        click_target: "key:verbose",
        slash: "/verbose",
        description: "toggle expanded tools and thinking",
    },
    CommandSpec {
        id: CommandId::ThinkingDisplay,
        group: CommandGroup::View,
        label: "thinking view",
        key: "alt+y",
        click_target: "key:thinking",
        slash: "/thinking",
        description: "cycle thinking visibility",
    },
    CommandSpec {
        id: CommandId::TranscriptMode,
        group: CommandGroup::View,
        label: "tool calls view",
        key: "alt+g",
        click_target: "key:tools",
        slash: "/tools",
        description: "cycle compact, detailed, verbose",
    },
    CommandSpec {
        id: CommandId::Settings,
        group: CommandGroup::Ez,
        label: "settings",
        key: "alt+,",
        click_target: "key:settings",
        slash: "/settings",
        description: "every setting",
    },
    CommandSpec {
        id: CommandId::Help,
        group: CommandGroup::Ez,
        label: "help",
        key: "^p  ?",
        click_target: "key:palette",
        slash: "/help",
        description: "every command and key",
    },
    CommandSpec {
        id: CommandId::Setup,
        group: CommandGroup::Ez,
        label: "setup",
        key: "alt+o",
        click_target: "key:setup",
        slash: "/setup",
        description: "choose look, model and mode again",
    },
    CommandSpec {
        id: CommandId::Doctor,
        group: CommandGroup::Ez,
        label: "doctor",
        key: "alt+d",
        click_target: "key:doctor",
        slash: "/doctor",
        description: "check the terminal and setup",
    },
    CommandSpec {
        id: CommandId::Quit,
        group: CommandGroup::Ez,
        label: "quit",
        key: "^c ^c",
        click_target: "key:quit",
        slash: "/quit",
        description: "leave; the session is saved",
    },
];
