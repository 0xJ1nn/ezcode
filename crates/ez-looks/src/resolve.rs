//! State fallback resolution (`work/think` -> `work` -> `here`) and creating packs from user-dropped files.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::pack::{LoadedPack, LookError, LookSpec, PackManifest, PackPlace, check_safe_asset, validate_pack};

/// Resolved asset or figure reference for a crew member in a specific state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedLook {
    /// Picture or clip file path inside the pack folder.
    Picture {
        /// Absolute file path inside the pack folder.
        path: PathBuf,
        /// State key that matched after fallback.
        matched_state: String,
        /// True when the look requests no idle motion.
        still: bool,
    },
    /// Sprite sheet image plus matched state row name.
    Sheet {
        /// Absolute sprite sheet image path.
        path: PathBuf,
        /// State key that matched after fallback.
        matched_state: String,
    },
    /// 3D model file (`.vrm` or `.glb`).
    Model {
        /// Absolute model path.
        path: PathBuf,
        /// Requested state name for animation clip lookup.
        state: String,
    },
    /// Procedural soft jelly look (rendered natively by the app).
    Soft {
        /// Look display name.
        name: String,
        /// Requested state name.
        state: String,
    },
}

/// Resolves `state` against `look` inside `pack`, falling back from `a/b` to `a` to `here`.
pub fn resolve_state(pack: &LoadedPack, look_id: &str, state: &str) -> Option<ResolvedLook> {
    let spec = pack.manifest.looks.get(look_id)?;
    match spec {
        LookSpec::Picture { states, still, .. } => {
            let (matched, rel) = pick_state(states, state)?;
            let path = check_safe_asset(&pack.folder, rel, false).ok()?;
            Some(ResolvedLook::Picture {
                path,
                matched_state: matched,
                still: *still,
            })
        }
        LookSpec::Sheet { file, rows, .. } => {
            let (matched, _) = pick_state(rows, state)?;
            let path = check_safe_asset(&pack.folder, file, false).ok()?;
            Some(ResolvedLook::Sheet {
                path,
                matched_state: matched,
            })
        }
        LookSpec::Model { file, .. } => {
            let path = check_safe_asset(&pack.folder, file, true).ok()?;
            Some(ResolvedLook::Model {
                path,
                state: state.to_owned(),
            })
        }
        LookSpec::Soft { name, .. } => Some(ResolvedLook::Soft {
            name: name.clone(),
            state: state.to_owned(),
        }),
    }
}

fn pick_state<'a, V>(map: &'a BTreeMap<String, V>, requested: &str) -> Option<(String, &'a V)> {
    if let Some(val) = map.get(requested) {
        return Some((requested.to_owned(), val));
    }
    if let Some((prefix, _)) = requested.split_once('/')
        && let Some(val) = map.get(prefix)
    {
        return Some((prefix.to_owned(), val));
    }
    map.get("here").map(|val| ("here".to_owned(), val))
}

/// Creates a local user pack in `packs_root/<slug>/` from dropped `(state, source_file)` pairs.
pub fn create_picture_pack(
    packs_root: &Path,
    slug: &str,
    title: &str,
    state_files: &[(&str, &Path)],
) -> Result<LoadedPack, LookError> {
    let folder = packs_root.join(slug);
    fs::create_dir_all(&folder).map_err(|error| LookError::Io {
        path: folder.clone(),
        message: error.to_string(),
    })?;
    let mut states = BTreeMap::new();
    for (state, src) in state_files {
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| LookError::Invalid {
                name: slug.to_owned(),
                reason: format!("file `{}` has no extension", src.display()),
            })?;
        let safe_name = format!("{}.{ext}", state.replace('/', "-"));
        let dest = check_safe_asset(&folder, &safe_name, false).map_err(|reason| LookError::Invalid {
            name: slug.to_owned(),
            reason,
        })?;
        fs::copy(src, &dest).map_err(|error| LookError::Io {
            path: dest,
            message: error.to_string(),
        })?;
        states.insert((*state).to_owned(), safe_name);
    }
    if !states.contains_key("here")
        && let Some((_, first)) = states.iter().next()
    {
        states.insert("here".to_owned(), first.clone());
    }
    let mut looks = BTreeMap::new();
    looks.insert(
        slug.to_owned(),
        LookSpec::Picture {
            name: title.to_owned(),
            states,
            cut: None,
            still: false,
        },
    );
    let manifest = PackManifest {
        pack: 1,
        name: slug.to_owned(),
        title: title.to_owned(),
        about: Some("Created from your own pictures.".to_owned()),
        by: None,
        license: "Personal".to_owned(),
        looks,
        states: BTreeMap::new(),
        colours: BTreeMap::new(),
        background: None,
    };
    validate_pack(&folder, &manifest)?;
    let manifest_path = folder.join("pack.json");
    let json = serde_json::to_string_pretty(&manifest).map_err(|error| LookError::Invalid {
        name: slug.to_owned(),
        reason: error.to_string(),
    })?;
    fs::write(&manifest_path, json).map_err(|error| LookError::Io {
        path: manifest_path,
        message: error.to_string(),
    })?;
    Ok(LoadedPack {
        manifest,
        place: PackPlace::User,
        folder,
    })
}

#[cfg(test)]
mod tests {
    use super::{ResolvedLook, create_picture_pack, resolve_state};
    use crate::pack::{LookError, check_safe_asset};

    #[test]
    fn resolves_state_with_prefix_and_here_fallback() -> Result<(), LookError> {
        let root = std::env::temp_dir().join(format!("ez-looks-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).ok();
        let src_here = root.join("src_here.png");
        let src_work = root.join("src_work.png");
        std::fs::write(&src_here, b"png").ok();
        std::fs::write(&src_work, b"png").ok();
        let pack = create_picture_pack(
            &root.join("packs"),
            "miso",
            "Miso",
            &[("here", &src_here), ("work", &src_work)],
        )?;
        let think = resolve_state(&pack, "miso", "work/think");
        assert!(matches!(think, Some(ResolvedLook::Picture { matched_state, .. }) if matched_state == "work"));
        let rest = resolve_state(&pack, "miso", "rest");
        assert!(matches!(rest, Some(ResolvedLook::Picture { matched_state, .. }) if matched_state == "here"));
        assert!(check_safe_asset(&pack.folder, "../escape.png", false).is_err());
        assert!(check_safe_asset(&pack.folder, "https://evil.test/a.png", false).is_err());
        assert!(check_safe_asset(&pack.folder, "script.svg", false).is_err());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
