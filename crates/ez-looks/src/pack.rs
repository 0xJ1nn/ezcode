//! `pack.json` format-1 parser, strict path confinement, and folder discovery.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Errors raised when loading or validating a theme/look pack.
#[derive(Debug, Error)]
pub enum LookError {
    /// Filesystem error reading a pack or asset.
    #[error("pack error at {path}: {message}")]
    Io {
        /// File or folder path.
        path: PathBuf,
        /// Underlying OS reason.
        message: String,
    },
    /// Invalid `pack.json` format or unsafe asset path.
    #[error("invalid pack `{name}`: {reason}")]
    Invalid {
        /// Pack folder or name.
        name: String,
        /// Concrete validation error.
        reason: String,
    },
}

/// Where a pack lives on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackPlace {
    /// Built-in default pack (such as Jelly).
    Builtin,
    /// User pack in `~/.config/ezcode/packs/<slug>/`.
    User,
    /// Project pack in `<project>/.ez/packs/<slug>/`.
    Project,
}

/// Four safe ways a crew look is drawn (pure data, never executable code).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "draw", rename_all = "snake_case")]
pub enum LookSpec {
    /// Still photos, drawings, cut-outs, GIF/WebP animations, or short clips per state.
    Picture {
        /// Display name.
        name: String,
        /// Relative asset paths keyed by state (`here` required).
        states: BTreeMap<String, String>,
        /// True for a transparent cut-out, false for a framed photo.
        #[serde(default)]
        cut: Option<bool>,
        /// Disable idle breathing/hopping animation.
        #[serde(default)]
        still: bool,
    },
    /// Sprite sheet with fixed frame cell size and state rows (Codex pet compatible).
    Sheet {
        /// Display name.
        name: String,
        /// Relative sprite sheet image path.
        file: String,
        /// `[width, height]` of one frame cell in pixels.
        cell: [f32; 2],
        /// State name -> `[row_index, frame_ms]`.
        rows: BTreeMap<String, Value>,
    },
    /// 3D character or figure (`.vrm` or `.glb`).
    Model {
        /// Display name.
        name: String,
        /// Relative `.vrm` or `.glb` path.
        file: String,
        /// Shading mode (`soft` or `toon`).
        #[serde(default)]
        shade: Option<String>,
        /// Optional hex tint `#RRGGBB`.
        #[serde(default)]
        tint: Option<String>,
    },
    /// Procedural soft jelly figure described purely as geometry parameters.
    Soft {
        /// Display name.
        name: String,
        /// Round body parts `[x, y, z, r]`.
        parts: Vec<Vec<f32>>,
        /// Eye descriptor.
        eyes: Value,
        /// Optional mouth descriptor.
        #[serde(default)]
        mouth: Option<Value>,
        /// Whether the figure floats (like a ghost).
        #[serde(default)]
        floats: bool,
    },
}

/// User-defined state rule inside a pack (e.g. "Coffee break" at 15:00).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomState {
    /// Human-readable state name.
    pub name: String,
    /// Schedule or event trigger expression.
    pub when: String,
}

/// Parsed `pack.json` manifest (format 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackManifest {
    /// Schema version (must be `1`).
    pub pack: u32,
    /// Pack slug (`[a-z0-9][a-z0-9-]*`).
    pub name: String,
    /// Display title.
    pub title: String,
    /// Short description.
    #[serde(default)]
    pub about: Option<String>,
    /// Author name.
    #[serde(default)]
    pub by: Option<String>,
    /// SPDX or plain-text license string.
    pub license: String,
    /// Named crew figures provided by this pack.
    #[serde(default)]
    pub looks: BTreeMap<String, LookSpec>,
    /// Optional custom state triggers.
    #[serde(default)]
    pub states: BTreeMap<String, CustomState>,
    /// Optional UI colour overrides (`#RRGGBB`).
    #[serde(default)]
    pub colours: BTreeMap<String, String>,
    /// Optional background picture or clip inside the pack folder.
    #[serde(default)]
    pub background: Option<String>,
}

/// A validated pack loaded from disk.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedPack {
    /// Parsed manifest.
    pub manifest: PackManifest,
    /// Pack location category.
    pub place: PackPlace,
    /// Root directory containing `pack.json` and all assets.
    pub folder: PathBuf,
}

/// Allowed image/clip extensions (no SVG scripts, no executables, no URLs).
const SEEN_EXTS: [&str; 8] = ["png", "jpg", "jpeg", "webp", "gif", "avif", "webm", "mp4"];
/// Allowed 3D model extensions.
const MODEL_EXTS: [&str; 2] = ["glb", "vrm"];

/// Checks that `rel` is a safe relative asset path inside `folder` with an allowed extension.
pub fn check_safe_asset(folder: &Path, rel: &str, model: bool) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains(':') {
        return Err(format!("asset path `{rel}` must be relative inside the pack folder"));
    }
    let path = Path::new(rel);
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(format!("asset path `{rel}` cannot escape the pack folder"));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let allowed: &[&str] = if model { &MODEL_EXTS } else { &SEEN_EXTS };
    if !allowed.contains(&ext.as_str()) {
        return Err(format!("unsupported asset extension `.{ext}` in `{rel}`"));
    }
    let joined = folder.join(path);
    if let (Ok(root_real), Ok(file_real)) = (folder.canonicalize(), joined.canonicalize())
        && !file_real.starts_with(&root_real)
    {
        return Err(format!("asset `{rel}` links outside the pack folder"));
    }
    Ok(joined)
}

/// Validates a [`PackManifest`] and every asset path it references.
pub fn validate_pack(folder: &Path, manifest: &PackManifest) -> Result<(), LookError> {
    let invalid = |reason: String| LookError::Invalid {
        name: manifest.name.clone(),
        reason,
    };
    if manifest.pack != 1 {
        return Err(invalid(format!("unsupported pack format {}", manifest.pack)));
    }
    if manifest.title.trim().is_empty() || manifest.title.contains('\n') {
        return Err(invalid("title must be one non-empty line".to_owned()));
    }
    if let Some(bg) = &manifest.background {
        check_safe_asset(folder, bg, false).map_err(invalid)?;
    }
    for (id, look) in &manifest.looks {
        match look {
            LookSpec::Picture { states, .. } => {
                if !states.contains_key("here") {
                    return Err(invalid(format!("look `{id}` must define a `here` state")));
                }
                for rel in states.values() {
                    check_safe_asset(folder, rel, false).map_err(invalid)?;
                }
            }
            LookSpec::Sheet { file, rows, .. } => {
                if !rows.contains_key("here") {
                    return Err(invalid(format!("sheet `{id}` must define a `here` row")));
                }
                check_safe_asset(folder, file, false).map_err(invalid)?;
            }
            LookSpec::Model { file, .. } => {
                check_safe_asset(folder, file, true).map_err(invalid)?;
            }
            LookSpec::Soft { .. } => {}
        }
    }
    Ok(())
}

/// Loads all valid packs from `user_dir` and optional `project_dir`.
pub fn load_packs(user_dir: Option<&Path>, project_dir: Option<&Path>) -> Result<Vec<LoadedPack>, LookError> {
    let mut out = Vec::new();
    if let Some(dir) = user_dir {
        scan_dir(dir, PackPlace::User, &mut out)?;
    }
    if let Some(dir) = project_dir {
        scan_dir(dir, PackPlace::Project, &mut out)?;
    }
    out.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
    Ok(out)
}

fn scan_dir(root: &Path, place: PackPlace, out: &mut Vec<LoadedPack>) -> Result<(), LookError> {
    if !root.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(root).map_err(|error| LookError::Io {
        path: root.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries.flatten() {
        let folder = entry.path();
        let manifest_path = folder.join("pack.json");
        if !folder.is_dir() || !manifest_path.is_file() {
            continue;
        }
        let raw = fs::read_to_string(&manifest_path).map_err(|error| LookError::Io {
            path: manifest_path.clone(),
            message: error.to_string(),
        })?;
        let manifest: PackManifest = serde_json::from_str(&raw).map_err(|error| LookError::Invalid {
            name: folder
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_owned(),
            reason: error.to_string(),
        })?;
        validate_pack(&folder, &manifest)?;
        out.push(LoadedPack {
            manifest,
            place,
            folder,
        });
    }
    Ok(())
}
