//! Where a tool may reach: paths inside the project, and the text files there.

use crate::shell_output;
use crate::tool::Context;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The largest file a tool opens, in bytes.
const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// The prefix a NUL byte marks as a binary file.
const BINARY_SNIFF: usize = 8 * 1024;
/// What a call returns when the user stopped the turn.
const CANCELLED: &str = "the call was cancelled";
/// Counter that keeps sibling temp file names unique inside one process.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Fails once the user has stopped the turn.
pub(crate) fn check_cancelled(ctx: &Context) -> Result<(), String> {
    if ctx.cancel.is_cancelled() {
        return Err(CANCELLED.to_owned());
    }
    Ok(())
}

/// The project directory with its links resolved, which every path is compared to.
pub(crate) async fn root(ctx: &Context) -> Result<PathBuf, String> {
    tokio::fs::canonicalize(&ctx.cwd)
        .await
        .map_err(|error| format!("cannot resolve the project directory {}: {error}", ctx.cwd.display()))
}

/// Resolves a path that exists, refusing one that leaves the project through `..` or a link.
pub(crate) async fn existing(ctx: &Context, path: &str) -> Result<PathBuf, String> {
    let root = root(ctx).await?;
    let resolved = tokio::fs::canonicalize(root.join(path))
        .await
        .map_err(|error| format!("cannot read {path}: {error}"))?;
    if !resolved.starts_with(&root) {
        return Err(outside(path, &root));
    }
    Ok(resolved)
}

/// Resolves a path to write, whose last parts may not exist yet, under the same rule.
pub(crate) async fn writable(ctx: &Context, path: &str) -> Result<PathBuf, String> {
    let root = root(ctx).await?;
    let mut known = root.join(path);
    let mut missing = Vec::new();
    let mut resolved = loop {
        match tokio::fs::canonicalize(&known).await {
            Ok(resolved) => {
                if !missing.is_empty() && tokio::fs::metadata(&resolved).await.is_ok_and(|meta| !meta.is_dir()) {
                    return Err(format!("cannot write {path}: a parent is not a directory"));
                }
                break resolved;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // A link to nowhere looks missing, but writing to it would follow the link.
                if tokio::fs::symlink_metadata(&known).await.is_ok() {
                    return Err(format!("{path} goes through a link whose target does not exist"));
                }
                let Some(Component::Normal(name)) = known.components().next_back() else {
                    return Err(format!("cannot write {path}: {error}"));
                };
                missing.push(name.to_owned());
                known.pop();
            }
            Err(error) => return Err(format!("cannot write {path}: {error}")),
        }
    };
    if !resolved.starts_with(&root) {
        return Err(format!("cannot write {path}: {}", outside(path, &root)));
    }
    resolved.extend(missing.iter().rev());
    Ok(resolved)
}

/// Opens a text file of the project, refusing directories, large files and binary ones.
pub(crate) async fn read_text(ctx: &Context, path: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let file = existing(ctx, path).await?;
    let bytes = text_of(&file, path).await?;
    Ok((file, bytes))
}

/// The text of a file to read: one of the project, of a folder the call may read too, or output a tool saved
/// because it was too long.
pub(crate) async fn read_only(ctx: &Context, path: &str) -> Result<Vec<u8>, String> {
    let file = match shell_output::saved(path).await {
        Some(file) => file,
        None => match elsewhere(ctx, path).await {
            Some(file) => file,
            None => existing(ctx, path).await?,
        },
    };
    text_of(&file, path).await
}

/// The file behind an absolute path in one of the call's readable folders, links resolved.
async fn elsewhere(ctx: &Context, path: &str) -> Option<PathBuf> {
    if !Path::new(path).is_absolute() {
        return None;
    }
    let file = tokio::fs::canonicalize(path).await.ok()?;
    for folder in &ctx.readable {
        if tokio::fs::canonicalize(folder)
            .await
            .is_ok_and(|folder| file.starts_with(folder))
        {
            return Some(file);
        }
    }
    None
}

async fn text_of(file: &Path, path: &str) -> Result<Vec<u8>, String> {
    let metadata = tokio::fs::metadata(file)
        .await
        .map_err(|error| format!("cannot read {path}: {error}"))?;
    if metadata.is_dir() {
        return Err(format!("{path} is a directory; name a file inside it"));
    }
    if metadata.len() > MAX_BYTES {
        return Err(format!("{path} is {} bytes; ez stops at 10 MB", metadata.len()));
    }
    let bytes = tokio::fs::read(file)
        .await
        .map_err(|error| format!("cannot read {path}: {error}"))?;
    if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
        return Err(format!("{path} is a binary file"));
    }
    Ok(bytes)
}

/// Writes `bytes` to a sibling temp file, syncs it, preserves mode, and renames it into place.
/// `path` comes from [`existing`] or [`writable`]. A link put there since then is replaced, not followed.
pub(crate) async fn atomic_write(path: &Path, bytes: &[u8], display: &str) -> Result<(), String> {
    let target = path.to_path_buf();
    let data = bytes.to_vec();
    tokio::task::spawn_blocking(move || atomic_write_sync(&target, &temp_sibling(&target), &data))
        .await
        .map_err(|error| format!("cannot write {display}: {error}"))?
        .map_err(|error| format!("cannot write {display}: {error}"))
}

fn atomic_write_sync(path: &Path, temp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let existing_perms = std::fs::metadata(path).ok().map(|meta| meta.permissions());
    let write_result = write_and_sync(temp, bytes, existing_perms);
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(temp);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(temp, path) {
        let _ = std::fs::remove_file(temp);
        return Err(error);
    }
    Ok(())
}

fn write_and_sync(temp: &Path, bytes: &[u8], perms: Option<std::fs::Permissions>) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(temp)?;
    file.write_all(bytes)?;
    if let Some(perms) = perms {
        file.set_permissions(perms)?;
    }
    file.sync_data()?;
    Ok(())
}

fn temp_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_name = format!(".{name}.ez-tmp-{}-{id}", std::process::id());
    match path.parent() {
        Some(parent) => parent.join(temp_name),
        None => PathBuf::from(temp_name),
    }
}

fn outside(path: &str, root: &Path) -> String {
    format!("{path} is outside the project directory {}", root.display())
}
