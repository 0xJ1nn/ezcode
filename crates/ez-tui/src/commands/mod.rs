//! Single command registry: every action owns a key, a click target, and a palette entry.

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
    /// Open Provider login screen.
    Login,
    /// Open Usage screen.
    Usage,
    /// Open Context screen.
    Context,
    /// Toggle right context sidebar.
    ToggleSidebar,
    /// Open Loader gallery.
    Loaders,
    /// Open Settings screen.
    Settings,
    /// Open Keys help dialog (`?` / `F1`).
    Keys,
    /// Open Doctor screen.
    Doctor,
    /// Open Command palette (`^p`).
    Palette,
    /// Open Find bar (`^f`).
    Find,
    /// Cycle permission mode (`shift+tab`).
    CycleMode,
    /// Compact context transcript.
    Compact,
    /// Quit ezCODE (`^c ^c`).
    Quit,
}

/// One registered command exposed identically via keyboard, pointer, and palette.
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
}

/// Complete v0.1 command registry.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: CommandId::Palette,
        group: CommandGroup::Recent,
        label: "commands",
        key: "^p",
        click_target: "key:palette",
    },
    CommandSpec {
        id: CommandId::Rewind,
        group: CommandGroup::Recent,
        label: "rewind to a turn",
        key: "esc esc",
        click_target: "key:rewind",
    },
    CommandSpec {
        id: CommandId::Models,
        group: CommandGroup::Recent,
        label: "switch model",
        key: "alt+p",
        click_target: "header:model",
    },
    CommandSpec {
        id: CommandId::NewSession,
        group: CommandGroup::Session,
        label: "new session",
        key: "^n",
        click_target: "rail:new",
    },
    CommandSpec {
        id: CommandId::Sessions,
        group: CommandGroup::Session,
        label: "sessions",
        key: "^s",
        click_target: "header:folder",
    },
    CommandSpec {
        id: CommandId::Find,
        group: CommandGroup::Session,
        label: "find in session",
        key: "^f",
        click_target: "key:find",
    },
    CommandSpec {
        id: CommandId::Compact,
        group: CommandGroup::Session,
        label: "compact context",
        key: "alt+c",
        click_target: "ctx:compact",
    },
    CommandSpec {
        id: CommandId::CycleMode,
        group: CommandGroup::Session,
        label: "cycle mode",
        key: "shift+tab",
        click_target: "header:mode",
    },
    CommandSpec {
        id: CommandId::Login,
        group: CommandGroup::Models,
        label: "log in to a provider",
        key: "alt+l",
        click_target: "models:login",
    },
    CommandSpec {
        id: CommandId::Usage,
        group: CommandGroup::Models,
        label: "usage and limits",
        key: "alt+u",
        click_target: "stage:cost",
    },
    CommandSpec {
        id: CommandId::Home,
        group: CommandGroup::View,
        label: "home",
        key: "alt+h",
        click_target: "header:logo",
    },
    CommandSpec {
        id: CommandId::Context,
        group: CommandGroup::View,
        label: "context",
        key: "alt+x",
        click_target: "header:ctx",
    },
    CommandSpec {
        id: CommandId::ToggleSidebar,
        group: CommandGroup::View,
        label: "toggle sidebar",
        key: "alt+s",
        click_target: "side:toggle",
    },
    CommandSpec {
        id: CommandId::Loaders,
        group: CommandGroup::View,
        label: "loader gallery",
        key: "alt+g",
        click_target: "settings:loaders",
    },
    CommandSpec {
        id: CommandId::Settings,
        group: CommandGroup::Ez,
        label: "settings",
        key: "alt+,",
        click_target: "key:settings",
    },
    CommandSpec {
        id: CommandId::Keys,
        group: CommandGroup::Ez,
        label: "keys",
        key: "?",
        click_target: "key:keys",
    },
    CommandSpec {
        id: CommandId::Doctor,
        group: CommandGroup::Ez,
        label: "doctor",
        key: "alt+d",
        click_target: "key:doctor",
    },
    CommandSpec {
        id: CommandId::Quit,
        group: CommandGroup::Ez,
        label: "quit",
        key: "^c ^c",
        click_target: "key:quit",
    },
];

/// Filters registered commands by case-insensitive substring match against label or group.
pub fn filter_commands(query: &str) -> Vec<&'static CommandSpec> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return COMMANDS.iter().collect();
    }
    COMMANDS
        .iter()
        .filter(|cmd| {
            cmd.label.to_ascii_lowercase().contains(&needle)
                || cmd.group.title().contains(&needle)
                || cmd.key.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}
