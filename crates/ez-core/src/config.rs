//! JSONC configuration loading, project-over-user merging, and schema generation.

use std::path::{Path, PathBuf};

use ez_protocol::{Config, Hooks};
use thiserror::Error;

use crate::jsonc::strip_jsonc;
use crate::jsonc_edit::{remove, set};
use crate::project_config::keep_safe;
use crate::provider_config::{refuse_bad_key_env, refuse_key_literals};

/// Keys of older versions. A file that still has them loads, and they change nothing.
const RETIRED_KEYS: [&str; 3] = ["layout", "left_panel", "right_panel"];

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

/// Returns the default user config path (`~/.config/ezcode/config.jsonc`).
pub fn user_config_path() -> Option<PathBuf> {
    Some(ez_protocol::home::config_dir()?.join("ezcode").join("config.jsonc"))
}

/// Loads defaults, then the user's file, then what a project's `.ez/config.jsonc` may set.
pub fn load_config(user_path: Option<&Path>, project_dir: &Path) -> Result<Loaded, ConfigError> {
    let mut merged = serde_json::to_value(Config::default()).map_err(|error| ConfigError::Parse {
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

/// The hooks a project brings, which run only once the user has agreed to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectHooks {
    /// The project's folder.
    pub folder: PathBuf,
    /// What its config file says.
    pub hooks: Hooks,
}

/// Reads the hooks in a project's `.ez/config.jsonc`, when it has any.
pub fn load_project_hooks(project_dir: &Path) -> Result<Option<ProjectHooks>, ConfigError> {
    let Some(path) = project_config_path(project_dir) else {
        return Ok(None);
    };
    let Some(hooks) = parse_jsonc_file(&path)?.get_mut("hooks").map(serde_json::Value::take) else {
        return Ok(None);
    };
    let hooks: Hooks = serde_json::from_value(hooks).map_err(|error| ConfigError::Parse {
        path: path.display().to_string(),
        message: format!("hooks: {error}"),
    })?;
    let folder = path.parent().and_then(Path::parent).unwrap_or(project_dir);
    Ok((!hooks.is_empty()).then(|| ProjectHooks {
        folder: folder.to_path_buf(),
        hooks,
    }))
}

/// Writes what differs between `before` and `next` into the file at `path`, and nothing else.
pub fn save_config(before: &Config, next: &Config, path: &Path) -> Result<(), ConfigError> {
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
    let value = |config: &Config| serde_json::to_value(config).map_err(|error| parse(error.to_string()));
    for (keys, value) in changes(&value(before)?, &value(next)?) {
        text = match value {
            Some(value) => set(&text, &keys, &value),
            None => remove(&text, &keys),
        }
        .map_err(parse)?;
    }
    write_whole(path, &text).map_err(io)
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
    if let Some(object) = value.as_object_mut() {
        object.retain(|key, _| !RETIRED_KEYS.contains(&key.as_str()));
    }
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
    let top = cwd.ancestors().position(ez_protocol::repository::is_repository);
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
/// What is different in `after`, by its keys. `None` is for what is not there any more.
fn changes(before: &serde_json::Value, after: &serde_json::Value) -> Vec<(Vec<String>, Option<serde_json::Value>)> {
    let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else {
        return Vec::new();
    };
    let gone = before.keys().filter(|key| !after.contains_key(*key));
    let mut out: Vec<_> = gone.map(|key| (vec![key.clone()], None)).collect();
    for (key, next) in after {
        let old = before.get(key).unwrap_or(&serde_json::Value::Null);
        if old.is_object() && next.is_object() {
            for (mut path, value) in changes(old, next) {
                path.insert(0, key.clone());
                out.push((path, value));
            }
        } else if old != next {
            out.push((vec![key.clone()], Some(next.clone())));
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
