//! Live `ez-looks` pack discovery, state resolution, and custom look registration.

use std::fs;
use std::path::Path;

use ez_looks::{LoadedPack, LookSpec, PackPlace, ResolvedLook, create_picture_pack, load_packs, resolve_state};
use ez_protocol::{LookEntryRow, LookPackPlace, LookPackRow, LooksNews};
use serde_json::json;

/// Discovers look packs and resolves their `here` look states via `ez-looks`.
pub(super) fn load_looks_news(user_dir: Option<&Path>, project_root: &Path) -> LooksNews {
    let project_packs = project_root.join(".ez").join("packs");
    let mut problems = Vec::new();
    let packs = match load_packs(user_dir, Some(&project_packs)) {
        Ok(list) => list.into_iter().map(pack_row).collect(),
        Err(error) => {
            problems.push(error.to_string());
            Vec::new()
        }
    };
    LooksNews::List { packs, problems }
}

/// Validates and registers a custom picture look from `file_path`, resolving its `here` state via `ez-looks`.
pub(super) fn set_custom_look(
    user_packs: Option<&Path>,
    user_crew: Option<&Path>,
    project_root: &Path,
    slug: &str,
    title: &str,
    file_path: &str,
    member_slug: Option<&str>,
) -> LooksNews {
    let clean_slug = sanitize(if slug.trim().is_empty() { title } else { slug });
    if clean_slug.is_empty() {
        return failed(slug, "Look name cannot be empty.");
    }
    let src = Path::new(file_path.trim());
    if !src.is_file() {
        return failed(&clean_slug, format!("File not found: {}", src.display()));
    }
    let packs_root = project_root.join(".ez").join("packs");
    let packs_root = if packs_root.exists() || user_packs.is_none() {
        packs_root
    } else {
        user_packs.map(Path::to_path_buf).unwrap_or(packs_root)
    };
    let display = if title.trim().is_empty() {
        clean_slug.clone()
    } else {
        title.trim().to_owned()
    };
    let pack = match create_picture_pack(&packs_root, &clean_slug, &display, &[("here", src)]) {
        Ok(pack) => pack,
        Err(err) => return failed(&clean_slug, err.to_string()),
    };
    let Some(ResolvedLook::Picture {
        path, matched_state, ..
    }) = resolve_state(&pack, &clean_slug, "here")
    else {
        return failed(&clean_slug, "Could not resolve the `here` state for this look.");
    };
    if let Some(member) = member_slug.filter(|s| !s.trim().is_empty()) {
        let look_ref = format!("{clean_slug}/{clean_slug}");
        let _ = update_member_look(user_crew, project_root, member, &look_ref);
    }
    LooksNews::CustomResolved {
        slug: clean_slug,
        resolved_state: matched_state,
        path: path.display().to_string(),
        problem: None,
    }
}

fn update_member_look(
    user_crew: Option<&Path>,
    project_root: &Path,
    member_slug: &str,
    look_ref: &str,
) -> Result<(), String> {
    let project_folder = project_root.join(".ez").join("crew").join(member_slug);
    let folder = if project_folder.is_dir() {
        project_folder
    } else if let Some(dir) = user_crew.map(|u| u.join(member_slug)).filter(|p| p.is_dir()) {
        dir
    } else {
        return Err(format!("member `{member_slug}` not found"));
    };
    let mine_path = folder.join("mine.jsonc");
    let mut obj = fs::read_to_string(&mine_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&ez_core::jsonc::strip_jsonc(&raw)).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    obj.insert("look".to_owned(), json!(look_ref));
    let text = serde_json::to_string_pretty(&obj).map_err(|e| e.to_string())?;
    fs::write(&mine_path, text).map_err(|e| e.to_string())
}

fn failed(slug: &str, reason: impl Into<String>) -> LooksNews {
    LooksNews::CustomResolved {
        slug: slug.to_owned(),
        resolved_state: String::new(),
        path: String::new(),
        problem: Some(reason.into()),
    }
}

fn sanitize(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn pack_row(pack: LoadedPack) -> LookPackRow {
    let looks = pack
        .manifest
        .looks
        .iter()
        .map(|(id, spec)| {
            let (name, kind) = match spec {
                LookSpec::Picture { name, .. } => (name.clone(), "picture"),
                LookSpec::Sheet { name, .. } => (name.clone(), "sheet"),
                LookSpec::Model { name, .. } => (name.clone(), "model"),
                LookSpec::Soft { name, .. } => (name.clone(), "soft"),
            };
            let resolved_state = match resolve_state(&pack, id, "here") {
                Some(ResolvedLook::Picture { matched_state, .. } | ResolvedLook::Sheet { matched_state, .. }) => {
                    matched_state
                }
                Some(ResolvedLook::Model { state, .. } | ResolvedLook::Soft { state, .. }) => state,
                None => "missing".to_owned(),
            };
            LookEntryRow {
                id: id.clone(),
                name,
                kind: kind.to_owned(),
                resolved_state,
            }
        })
        .collect();
    LookPackRow {
        name: pack.manifest.name,
        title: pack.manifest.title,
        about: pack.manifest.about,
        by: pack.manifest.by,
        license: pack.manifest.license,
        place: match pack.place {
            PackPlace::Builtin => LookPackPlace::Builtin,
            PackPlace::User => LookPackPlace::User,
            PackPlace::Project => LookPackPlace::Project,
        },
        looks,
        has_background: pack.manifest.background.is_some(),
    }
}
