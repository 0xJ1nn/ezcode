//! Reads the disk state of a file and puts back what it held before a turn.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::checkpoint::FileChange;
use crate::checkpoint_key::own_key;

static TEMP: AtomicU64 = AtomicU64::new(0);

/// Files larger than this are left out of rewind snapshots, as they are from the shadow repository.
const MAX_BYTES: u64 = 10 * 1024 * 1024;

/// What reading a file found, where only `Absent` means there is no file.
pub(crate) enum DiskContent {
    Absent,
    Present(Vec<u8>),
    Unreadable,
}

/// Reads a regular file, telling absence apart from a read error.
pub(crate) fn disk_content(path: &Path) -> DiskContent {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return DiskContent::Absent,
        Err(_) => return DiskContent::Unreadable,
    };
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return DiskContent::Unreadable;
    }
    match std::fs::read(path) {
        Ok(content) => DiskContent::Present(content),
        Err(error) if error.kind() == ErrorKind::NotFound => DiskContent::Absent,
        Err(_) => DiskContent::Unreadable,
    }
}

/// Restores what a file held before a turn, or removes it if it did not exist.
pub(crate) fn put_back(change: &FileChange) -> std::io::Result<()> {
    if own_key(&change.path) != change.path {
        return Err(std::io::Error::other("a folder on the way is a link now"));
    }
    match &change.before {
        Some(content) => {
            match disk_content(&change.path) {
                DiskContent::Present(actual) if actual == *content => return Ok(()),
                DiskContent::Unreadable => {
                    return Err(std::io::Error::other("file could not be read"));
                }
                DiskContent::Absent | DiskContent::Present(_) => {}
            }
            if let Some(parent) = change.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            replace(&change.path, content)
        }
        None => match std::fs::remove_file(&change.path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}

/// Replaces the file in one step, so a full disk leaves it as it was and a retry can work.
fn replace(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let permissions = std::fs::symlink_metadata(path).ok().map(|meta| meta.permissions());
    if permissions.as_ref().is_some_and(std::fs::Permissions::readonly) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let unique = TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".ez-tmp-put-back-{}-{unique}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    if permissions.is_some() {
        // Nobody else reads it before it has the mode of the file it replaces.
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let written = options
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| file.write_all(content))
        .and_then(|()| permissions.map_or(Ok(()), |kept| std::fs::set_permissions(&temp, kept)))
        .and_then(|()| std::fs::rename(&temp, path));
    written.inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}
