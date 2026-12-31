//! Widget manifest format-1 loader (`widget.json`) matching `widget.schema.json`.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised when reading or validating a widget.
#[derive(Debug, Error)]
pub enum WidgetError {
    /// Filesystem read/write failure.
    #[error("widget file error at {path}: {message}")]
    Io {
        /// File or folder path.
        path: PathBuf,
        /// Underlying OS reason.
        message: String,
    },
    /// Invalid `widget.json` manifest or unsafe path.
    #[error("invalid widget `{name}`: {reason}")]
    Invalid {
        /// Widget name or slug.
        name: String,
        /// Concrete validation failure.
        reason: String,
    },
}

/// Where a widget is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetPlace {
    /// Pinned globally in `~/.config/ezcode/widgets/`.
    Pinned,
    /// Project widget in `<project>/.ez/widgets/`.
    Project,
    /// Ephemeral session widget.
    Session,
}

/// Where a widget reads its live data from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WidgetSource {
    /// Built-in session metric (`tests`, `changes`, `todo`, `context`, `spend`, `steps`, `crew`).
    Session {
        /// Session signal key.
        session: String,
    },
    /// Built-in git summary (`commits`, `branch`, `changes`).
    Git {
        /// Git view key.
        git: String,
    },
    /// Relative file inside the project.
    File {
        /// Project-relative file path.
        file: String,
        /// Parser format (`checklist`, `json`, `csv`, `number`, `lines`).
        read: String,
    },
    /// Project command (requires user approval unless in Bypass mode).
    Command {
        /// Command line.
        command: String,
    },
    /// MCP server tool call.
    Mcp {
        /// Server and tool name (`server__tool`).
        mcp: String,
    },
}

/// The nine built-in declarative card layouts for Form widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormLook {
    /// Single headline number with label.
    Number,
    /// Progress bar with done/total.
    Bar,
    /// Vertical checklist or row list.
    List,
    /// Line chart over numeric points.
    Line,
    /// Compact sparkline.
    Spark,
    /// Key-value table.
    Kv,
    /// Status badge list.
    Status,
    /// Multi-column grid.
    Grid,
    /// Tabular rows.
    Table,
}

/// How a widget turns its data into a picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WidgetShow {
    /// Declarative form rendered natively by ezCODE without executing code.
    Form {
        /// Which built-in layout to draw.
        look: FormLook,
        /// Optional JSON pointer to the primary value or series.
        #[serde(default)]
        points: Option<String>,
        /// Optional unit suffix (e.g. `%`, `ms`, `tests`).
        #[serde(default)]
        unit: Option<String>,
    },
    /// Sandboxed Rust/WebAssembly widget program executed in `ez-widget-host`.
    Program {
        /// Relative `.wasm` or `.rs` entry file inside the widget folder.
        program: String,
    },
}

/// Parsed `widget.json` manifest (format 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetManifest {
    /// Format version (must be `1`).
    pub widget: u32,
    /// Card title (one line).
    pub name: String,
    /// Short gallery description (one line).
    pub about: String,
    /// Optional icon name or safe relative icon path.
    #[serde(default)]
    pub icon: Option<String>,
    /// Data source.
    pub from: WidgetSource,
    /// Refresh cadence (`change`, `turn`, or seconds).
    #[serde(default)]
    pub every: Option<String>,
    /// Visual presentation (Form or sandboxed Program).
    pub show: WidgetShow,
    /// Optional filename presence matcher (e.g. `RELEASE.md`) for automatic session selection.
    #[serde(default)]
    pub fits_file: Option<String>,
}

/// A validated widget loaded from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedWidget {
    /// Folder or file slug.
    pub slug: String,
    /// Validated manifest.
    pub manifest: WidgetManifest,
    /// Scope where the widget was found.
    pub place: WidgetPlace,
    /// Folder containing the widget.
    pub folder: PathBuf,
}

/// Validates that `rel` stays inside the widget or project folder without traversal.
pub fn is_safe_relative(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains(':') {
        return false;
    }
    !Path::new(rel)
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
}

/// Validates a widget manifest against format-1 safety rules.
pub fn validate_manifest(slug: &str, manifest: &WidgetManifest) -> Result<(), WidgetError> {
    let bad = |reason: &str| WidgetError::Invalid {
        name: slug.to_owned(),
        reason: reason.to_owned(),
    };
    if manifest.widget != 1 {
        return Err(bad("widget version must be 1"));
    }
    if manifest.name.trim().is_empty() || manifest.name.contains('\n') {
        return Err(bad("name must be one non-empty line"));
    }
    if let WidgetSource::File { file, .. } = &manifest.from
        && !is_safe_relative(file)
    {
        return Err(bad("file source cannot escape the project directory"));
    }
    if let WidgetShow::Program { program } = &manifest.show
        && !is_safe_relative(program)
    {
        return Err(bad("program path cannot escape the widget folder"));
    }
    Ok(())
}

/// Loads all widgets from user pinned dir and project `.ez/widgets/`.
pub fn load_widgets(user_dir: Option<&Path>, project_dir: Option<&Path>) -> Result<Vec<LoadedWidget>, WidgetError> {
    let mut out = Vec::new();
    if let Some(dir) = user_dir {
        scan_dir(dir, WidgetPlace::Pinned, &mut out)?;
    }
    if let Some(dir) = project_dir {
        scan_dir(dir, WidgetPlace::Project, &mut out)?;
    }
    Ok(out)
}

fn scan_dir(root: &Path, place: WidgetPlace, out: &mut Vec<LoadedWidget>) -> Result<(), WidgetError> {
    if !root.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(root).map_err(|error| WidgetError::Io {
        path: root.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        let (slug, manifest_path, folder) = if path.is_dir() {
            let Some(slug) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let file = path.join("widget.json");
            if !file.is_file() {
                continue;
            }
            (slug.to_owned(), file, path)
        } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let Some(slug) = path.file_stem().and_then(|n| n.to_str()) else {
                continue;
            };
            (slug.to_owned(), path.clone(), root.to_path_buf())
        } else {
            continue;
        };
        let raw = fs::read_to_string(&manifest_path).map_err(|error| WidgetError::Io {
            path: manifest_path,
            message: error.to_string(),
        })?;
        let manifest: WidgetManifest = serde_json::from_str(&raw).map_err(|error| WidgetError::Invalid {
            name: slug.clone(),
            reason: error.to_string(),
        })?;
        validate_manifest(&slug, &manifest)?;
        out.push(LoadedWidget {
            slug,
            manifest,
            place,
            folder,
        });
    }
    Ok(())
}
