//! Single command registry: every action owns a key, a click target, a slash name, and a palette entry.

use ez_core::PermissionMode;

/// Logical screen groups matching the Command palette layout.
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
    /// Short lowercase heading printed inside the palette.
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
    /// Open Provider login screen.
    Login,
    /// Open Usage screen.
    Usage,
    /// Open Context screen.
    Context,
    /// Go through setup again.
    Setup,
    /// See what the session changed.
    Diff,
    /// Have the changes committed.
    Commit,
    /// Show or hide the left panel.
    ToggleLeft,
    /// Show or hide the right panel.
    ToggleRight,
    /// Open Loader gallery.
    Loaders,
    /// Open Settings screen.
    Settings,
    /// Open Help screen (`?` / `F1`).
    Keys,
    /// Open Doctor screen.
    Doctor,
    /// Open Command palette (`^p`).
    Palette,
    /// Open Find bar (`^f`).
    Find,
    /// Cycle permission mode (`shift+tab`).
    CycleMode,
    /// Work in one permission mode.
    SetMode(PermissionMode),
    /// Compact context transcript.
    Compact,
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
        id: CommandId::Palette,
        group: CommandGroup::Recent,
        label: "commands",
        key: "^p",
        click_target: "key:palette",
        slash: "",
        description: "open the command palette",
    },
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
        description: "pick a model or provider",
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
        id: CommandId::SetMode(PermissionMode::Ask),
        group: CommandGroup::Session,
        label: "ask mode",
        key: "shift+tab",
        click_target: "mode:0",
        slash: "/ask",
        description: "ask before every change",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Build),
        group: CommandGroup::Session,
        label: "build mode",
        key: "shift+tab",
        click_target: "mode:1",
        slash: "/build",
        description: "edit, ask to leave the sandbox",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Auto),
        group: CommandGroup::Session,
        label: "auto mode",
        key: "shift+tab",
        click_target: "mode:2",
        slash: "/auto",
        description: "never ask, in a sandbox",
    },
    CommandSpec {
        id: CommandId::SetMode(PermissionMode::Bypass),
        group: CommandGroup::Session,
        label: "bypass mode",
        key: "shift+tab",
        click_target: "mode:3",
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
        label: "usage and limits",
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
        description: "context contents and cost",
    },
    CommandSpec {
        id: CommandId::ToggleLeft,
        group: CommandGroup::View,
        label: "left panel",
        key: "alt+b",
        click_target: "side:left",
        slash: "",
        description: "show or hide the left panel",
    },
    CommandSpec {
        id: CommandId::ToggleRight,
        group: CommandGroup::View,
        label: "right panel",
        key: "alt+s",
        click_target: "side:right",
        slash: "",
        description: "show or hide the right panel",
    },
    CommandSpec {
        id: CommandId::Loaders,
        group: CommandGroup::View,
        label: "loader gallery",
        key: "alt+g",
        click_target: "settings:loaders",
        slash: "/loaders",
        description: "preview every loader animation",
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
        id: CommandId::Keys,
        group: CommandGroup::Ez,
        label: "keys",
        key: "?",
        click_target: "key:keys",
        slash: "/keys",
        description: "help, commands and shortcuts",
    },
    CommandSpec {
        id: CommandId::Setup,
        group: CommandGroup::Ez,
        label: "setup",
        key: "alt+o",
        click_target: "key:setup",
        slash: "/setup",
        description: "go through setup again",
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

/// Finds the command with slash name `name`, including its leading slash.
pub fn find_slash(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|cmd| !cmd.slash.is_empty() && cmd.slash == name)
}

/// Returns registered commands with a slash name matching `query`.
/// Start of the name comes first; otherwise the query may appear in the name or description.
pub fn slash_matches(query: &str) -> Vec<&'static CommandSpec> {
    let needle = query.to_ascii_lowercase();
    let named: Vec<&'static CommandSpec> = COMMANDS.iter().filter(|cmd| !cmd.slash.is_empty()).collect();
    let prefix: Vec<&'static CommandSpec> = named
        .iter()
        .copied()
        .filter(|cmd| cmd.slash[1..].to_ascii_lowercase().starts_with(&needle))
        .collect();
    if !prefix.is_empty() {
        return prefix;
    }
    named
        .into_iter()
        .filter(|cmd| {
            cmd.slash[1..].to_ascii_lowercase().contains(&needle)
                || cmd.description.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// Filters registered commands by case-insensitive substring match against label, description, group or key.
pub fn filter_commands(query: &str) -> Vec<&'static CommandSpec> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return COMMANDS.iter().collect();
    }
    COMMANDS
        .iter()
        .filter(|cmd| {
            cmd.label.to_ascii_lowercase().contains(&needle)
                || cmd.description.to_ascii_lowercase().contains(&needle)
                || cmd.group.title().contains(&needle)
                || cmd.key.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}
