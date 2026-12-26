//! JSONC configuration loading, project-over-user merging, and schema generation.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ez_models::Effort;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::jsonc::strip_jsonc;
use crate::jsonc_edit::set;
use crate::project_config::keep_safe;
use crate::provider_config::{ProviderConfig, refuse_bad_key_env, refuse_key_literals};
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

/// What a session may do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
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

/// Permission rule lists configured by the user or project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PermissionRules {
    /// Active mode controlling default prompt behaviour.
    pub mode: PermissionMode,
    /// Whether Build and Auto run commands in the sandbox. Without it, Build asks before each one.
    pub sandbox: bool,
    /// Wildcard command or path patterns allowed without asking.
    pub allow: Vec<String>,
    /// Wildcard command or path patterns always refused.
    pub deny: Vec<String>,
}

impl Default for PermissionRules {
    fn default() -> Self {
        Self {
            mode: PermissionMode::default(),
            sandbox: true,
            allow: Vec::new(),
            deny: Vec::new(),
        }
    }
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
    /// Active provider name (e.g. `anthropic`, `openai`, `ollama`). Empty until one is picked.
    pub provider: String,
    /// Active model identifier inside `provider`.
    pub model: String,
    /// How hard the model thinks. One that does not know the level gets the nearest one it does.
    pub effort: Effort,
    /// Optional base URL override for OpenAI-compatible or local servers.
    pub base_url: Option<String>,
    /// How many tokens `model` can hold, for a model the catalog does not know.
    pub context_window: Option<u64>,
    /// Per-provider addresses, formats, key variables and model limits.
    pub providers: BTreeMap<String, ProviderConfig>,
    /// Active permission mode and allow/deny rule patterns.
    pub permissions: PermissionRules,
    /// Show the left panel. Without a value, wide windows do.
    pub left_panel: Option<bool>,
    /// Show the right panel. Without a value, all but narrow windows do.
    pub right_panel: Option<bool>,
    /// What Enter does with a message while a turn runs.
    pub while_working: WhileWorking,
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
            // Paying for a model or running one locally is the user's choice, so none is made here.
            provider: String::new(),
            model: String::new(),
            effort: Effort::Medium,
            base_url: None,
            context_window: None,
            providers: BTreeMap::new(),
            permissions: PermissionRules::default(),
            left_panel: None,
            right_panel: None,
            while_working: WhileWorking::Queue,
            onboarded: false,
            styles: StyleChoices::default(),
        }
    }
}

/// A loaded config, and what a project asked for that only the user may decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    /// The config to run with.
    pub config: Config,
    /// Keys in the project's file that were left out.
    pub ignored: Vec<&'static str>,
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
        let mut schema = schemars::schema_for!(Config).to_value();
        if let Some(properties) = schema.get_mut("properties").and_then(serde_json::Value::as_object_mut) {
            properties.insert(
                "$schema".to_owned(),
                serde_json::json!({ "type": "string", "format": "uri" }),
            );
        }
        schema
    }

    /// Returns the default user config path (`~/.config/ezcode/config.jsonc`).
    pub fn user_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("ezcode").join("config.jsonc"))
    }

    /// Loads defaults, then the user's file, then what a project's `.ez/config.jsonc` may set.
    pub fn load(user_path: Option<&Path>, project_dir: &Path) -> Result<Loaded, ConfigError> {
        let mut merged = serde_json::to_value(Self::default()).map_err(|error| ConfigError::Parse {
            path: "the defaults".to_owned(),
            message: error.to_string(),
        })?;
        let mut last = "the defaults".to_owned();
        if let Some(path) = user_path
            && path.exists()
        {
            let user = parse_jsonc_file(path)?;
            refuse_key_literals(&user, path)?;
            refuse_bad_key_env(&user, path)?;
            merge_objects(&mut merged, user);
            last = path.display().to_string();
        }
        let mut ignored = Vec::new();
        if let Some(project_path) = project_config_path(project_dir) {
            let mut project = parse_jsonc_file(&project_path)?;
            ignored = keep_safe(&mut project, &merged);
            // Only what is left counts: a project's providers are ignored, whatever they hold.
            refuse_key_literals(&project, &project_path)?;
            refuse_bad_key_env(&project, &project_path)?;
            merge_objects(&mut merged, project);
            last = project_path.display().to_string();
        }
        let config = serde_json::from_value(merged).map_err(|error| ConfigError::Parse {
            path: last,
            message: error.to_string(),
        })?;
        Ok(Loaded { config, ignored })
    }

    /// Writes what differs between `self` and `next` into the file at `path`, and nothing else.
    pub fn save_changes(&self, next: &Self, path: &Path) -> Result<(), ConfigError> {
        let parse = |message: String| ConfigError::Parse {
            path: path.display().to_string(),
            message,
        };
        let io = |source: std::io::Error| ConfigError::Io {
            path: path.display().to_string(),
            source,
        };
        let mut text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(io(error)),
        };
        let value = |config: &Self| serde_json::to_value(config).map_err(|error| parse(error.to_string()));
        for (keys, value) in changes(&value(self)?, &value(next)?) {
            text = set(&text, &keys, &value).map_err(parse)?;
        }
        write_whole(path, &text).map_err(io)
    }
}

fn parse_jsonc_file(path: &Path) -> Result<serde_json::Value, ConfigError> {
    let raw = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let clean = strip_jsonc(&raw);
    let mut value: serde_json::Value = serde_json::from_str(&clean).map_err(|error| ConfigError::Parse {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    if let Some(object) = value.as_object_mut()
        && let Some(schema) = object.remove("$schema")
        && !schema.is_string()
    {
        return Err(ConfigError::Parse {
            path: path.display().to_string(),
            message: "`$schema` must be a string".to_owned(),
        });
    }
    Ok(value)
}

/// The nearest `.ez/config.jsonc` from `cwd` up to the repository's top, or only `cwd` outside one.
fn project_config_path(cwd: &Path) -> Option<PathBuf> {
    let top = cwd.ancestors().position(|dir| dir.join(".git").exists());
    let mut folders: Vec<&Path> = cwd.ancestors().collect();
    folders.truncate(top.map_or(1, |at| at + 1));
    folders
        .into_iter()
        .map(|dir| dir.join(".ez").join("config.jsonc"))
        .find(|path| path.exists())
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

/// The keys whose values differ, as paths into the file.
fn changes(before: &serde_json::Value, after: &serde_json::Value) -> Vec<(Vec<String>, serde_json::Value)> {
    let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, next) in after {
        let old = before.get(key).unwrap_or(&serde_json::Value::Null);
        if old.is_object() && next.is_object() {
            for (mut path, value) in changes(old, next) {
                path.insert(0, key.clone());
                out.push((path, value));
            }
        } else if old != next {
            out.push((vec![key.clone()], next.clone()));
        }
    }
    out
}

/// Replaces the file in one step, so a crash leaves the old one. A linked file stays a link.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let temp = target.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, &target).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}
