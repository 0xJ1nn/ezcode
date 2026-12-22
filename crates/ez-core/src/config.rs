//! JSONC configuration loading, project-over-user merging, and schema generation.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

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

/// Terminal workspace layout preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    /// Adapts automatically from compact to wide based on terminal columns.
    #[default]
    Auto,
    /// Always use single-pane compact mode.
    Compact,
    /// Always prefer multi-pane layout when space permits.
    Wide,
}

/// Permission mode available in v0.1 (`Plan` and `Auto` arrive in v0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Asks before edits, writes, shell commands, and git commits.
    Ask,
    /// Allows file edits inside the project; asks before shell and git commits.
    #[default]
    Build,
}

/// Permission rule lists configured by the user or project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PermissionRules {
    /// Active mode controlling default prompt behaviour.
    pub mode: PermissionMode,
    /// Wildcard command or path patterns allowed without asking.
    pub allow: Vec<String>,
    /// Wildcard command or path patterns always refused.
    pub deny: Vec<String>,
}

/// Full ezCODE configuration loaded from user and project JSONC files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Active terminal colour look.
    pub look: Look,
    /// Active animation intensity.
    pub motion: Motion,
    /// Adaptive layout preference.
    pub layout: LayoutMode,
    /// Enable mouse clicks, wheel scroll, and drag selection.
    pub mouse: bool,
    /// Show timestamps and durations on transcript steps.
    pub timestamps: bool,
    /// Active provider name (e.g. `anthropic`, `openai`, `ollama`).
    pub provider: String,
    /// Active model identifier inside `provider`.
    pub model: String,
    /// Optional base URL override for OpenAI-compatible or local servers.
    pub base_url: Option<String>,
    /// Active permission mode and allow/deny rule patterns.
    pub permissions: PermissionRules,
    /// Whether the first-run onboarding/intro screen has been completed.
    pub onboarded: bool,
    /// Element styles for tabs, the bottom bar, tokens, tools and thinking.
    pub styles: StyleChoices,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            look: Look::Void,
            motion: Motion::Full,
            layout: LayoutMode::Auto,
            mouse: true,
            timestamps: true,
            provider: "anthropic".to_owned(),
            model: "claude-sonnet-5-5".to_owned(),
            base_url: None,
            permissions: PermissionRules::default(),
            onboarded: false,
            styles: StyleChoices::default(),
        }
    }
}

/// Errors raised when reading or parsing configuration JSONC files.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The file could not be read.
    #[error("cannot read config file {path}: {source}")]
    Io {
        /// File path that failed.
        path: String,
        /// Underlying OS error.
        source: std::io::Error,
    },
    /// The JSONC text did not match the `Config` schema.
    #[error("invalid config in {path}: {message}")]
    Parse {
        /// File path that failed.
        path: String,
        /// Parse error description.
        message: String,
    },
}

impl Config {
    /// Generates the JSON Schema for editor completion of `config.jsonc`.
    pub fn json_schema() -> serde_json::Value {
        schemars::schema_for!(Config).to_value()
    }

    /// Returns the default user config path (`~/.config/ezcode/config.jsonc`).
    pub fn user_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("ezcode").join("config.jsonc"))
    }

    /// Loads defaults, merges user config, then merges `.ezcode/config.jsonc` under `project_dir`.
    pub fn load(user_path: Option<&Path>, project_dir: &Path) -> Result<Self, ConfigError> {
        let mut merged = serde_json::to_value(Self::default()).unwrap_or_default();
        if let Some(path) = user_path
            && path.exists()
        {
            let value = parse_jsonc_file(path)?;
            merge_objects(&mut merged, value);
        }
        let project_path = project_dir.join(".ezcode").join("config.jsonc");
        if project_path.exists() {
            let value = parse_jsonc_file(&project_path)?;
            merge_objects(&mut merged, value);
        }
        serde_json::from_value(merged).map_err(|error| ConfigError::Parse {
            path: project_path.display().to_string(),
            message: error.to_string(),
        })
    }

    /// Writes `self` as pretty JSONC to `path`, creating parent directories when needed.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|error| ConfigError::Parse {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        std::fs::write(path, format!("{text}\n")).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })
    }
}

fn parse_jsonc_file(path: &Path) -> Result<serde_json::Value, ConfigError> {
    let raw = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let clean = strip_jsonc(&raw);
    serde_json::from_str(&clean).map_err(|error| ConfigError::Parse {
        path: path.display().to_string(),
        message: error.to_string(),
    })
}

fn merge_objects(base: &mut serde_json::Value, overlay: serde_json::Value) {
    if let (Some(base_map), serde_json::Value::Object(over_map)) = (base.as_object_mut(), overlay) {
        for (key, value) in over_map {
            match base_map.get_mut(&key) {
                Some(existing) if existing.is_object() && value.is_object() => {
                    merge_objects(existing, value);
                }
                _ => {
                    base_map.insert(key, value);
                }
            }
        }
    }
}

/// Strips `//` line comments, `/* ... */` block comments, and trailing commas from JSONC text.
pub fn strip_jsonc(input: &str) -> String {
    let mut no_comments = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            no_comments.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                no_comments.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            no_comments.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        no_comments.push(ch);
        i += 1;
    }
    strip_trailing_commas(&no_comments)
}

fn strip_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            out.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && matches!(chars[j], '}' | ']') {
                i += 1;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}
