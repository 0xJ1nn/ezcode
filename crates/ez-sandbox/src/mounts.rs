//! What a fenced command sees of the disk on Linux, as arguments for `bwrap`: everything read-only, a few places
//! open to changes, and on top of them what stays closed.

use std::ffi::OsString;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::closed::{Found, search};
use crate::places::{git_folders, keys};
use crate::stand_ins::StandIns;
use crate::{Fence, RUNS_LATER};

/// What git runs, or what names what it runs, in the folder of a repository.
const GIT_RUNS: [&str; 7] = [
    "hooks",
    "config",
    "config.worktree",
    "commondir",
    "gitdir",
    "modules",
    "worktrees",
];

/// Names in [`RUNS_LATER`] that programs look for in the home folder only, so nothing runs them in a project.
const HOME_ONLY: [&str; 8] = [
    ".bash_profile",
    ".bashrc",
    ".gitconfig",
    ".profile",
    ".ssh",
    ".zprofile",
    ".zshenv",
    ".zshrc",
];

/// How a place is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// It can be changed. A folder mounted on itself also keeps its name.
    Open,
    /// It can be read.
    Fixed,
    /// A folder without anything in it.
    Emptied,
    /// A file that cannot be opened.
    Shut,
}

/// The mounts of one command, and what has to stay in place until it ends.
pub(crate) struct Mounts {
    pub(crate) args: Vec<OsString>,
    pub(crate) _stand_ins: Option<StandIns>,
}

/// The mounts for a command. `cache` can be changed by it. `own` holds what the sandbox itself needs, and cannot.
pub(crate) fn for_command(fence: &Fence, cache: &Path, own: &Path) -> io::Result<Mounts> {
    let root = fence.root.canonicalize()?;
    let mut stand_ins = StandIns::open(&own.join("stand-ins"), &root)?;
    let args = work_out(fence, cache, own, |root, found, places| {
        places.push((root.to_path_buf(), How::Open));
        repositories(root, found, places, &mut stand_ins)?;
        runs_later(root, fence, places, &mut stand_ins)
    })?;
    Ok(Mounts {
        args,
        _stand_ins: Some(stand_ins),
    })
}

/// The mounts for a server. Stand-ins would lie in the user's way for as long as it runs. So the top of the project
/// is read-only, where nothing missing can appear, and only the folders in it are open.
pub(crate) fn for_server(fence: &Fence, cache: &Path, own: &Path) -> io::Result<Mounts> {
    let args = work_out(fence, cache, own, |root, found, places| {
        places.push((root.to_path_buf(), How::Fixed));
        for entry in std::fs::read_dir(root)?.flatten() {
            let runs_later = RUNS_LATER.iter().any(|name| entry.file_name() == *name);
            if entry.file_type()?.is_dir() && !runs_later {
                places.push((entry.path(), How::Open));
            }
        }
        let links = RUNS_LATER.iter().filter_map(|name| root.join(name).canonicalize().ok());
        let outside = git_folders(root);
        let repositories = found.repositories.iter().chain(&outside);
        let repositories = repositories.filter(|place| is_real(place)).cloned();
        places.extend(links.chain(repositories).map(|place| (place, How::Fixed)));
        Ok(())
    })?;
    Ok(Mounts { args, _stand_ins: None })
}

/// `project` adds what is special to the project, between the open places around it and what stays closed.
fn work_out(
    fence: &Fence,
    cache: &Path,
    own: &Path,
    project: impl FnOnce(&Path, &Found, &mut Vec<(PathBuf, How)>) -> io::Result<()>,
) -> io::Result<Vec<OsString>> {
    let root = fence.root.canonicalize()?;
    let shut = shut_file(own)?;
    // Under a link the same file has two paths. Only the real one can be mounted, and closes both.
    let key_places: Vec<PathBuf> = keys(&fence.home).into_iter().filter(|place| is_real(place)).collect();
    let mut places: Vec<(PathBuf, How)> = Vec::new();
    let temporary = fence.temporary.iter().filter_map(|place| place.canonicalize().ok());
    places.extend(temporary.map(|place| (place, How::Open)));
    places.push((cache.canonicalize()?, How::Open));
    places.push((own.canonicalize()?, How::Fixed));
    let found = search(&root, fence, &key_places);
    // First, since one of them can also be a folder that stays as it is.
    places.extend(found.held.iter().map(|place| (place.clone(), How::Open)));
    project(&root, &found, &mut places)?;
    places.extend(key_places.iter().map(|place| (place.clone(), closed(place))));
    let readable = fence.readable.iter().filter_map(|place| place.canonicalize().ok());
    let readable = readable.filter(|place| key_places.iter().any(|key| place.starts_with(key)));
    places.extend(readable.map(|place| (place, How::Fixed)));
    // A link with a secret name leads to a secret, whatever that one is called.
    let secrets = found.closed.iter().filter_map(|place| place.canonicalize().ok());
    places.extend(secrets.map(|place| (place.clone(), closed(&place))));
    Ok(arguments(places, &shut))
}

/// A mount hides what was mounted below it before, so outer places come first. At the same place the later one
/// counts.
fn arguments(mut places: Vec<(PathBuf, How)>, shut: &Path) -> Vec<OsString> {
    places.sort_by_key(|(place, _)| place.components().count());
    let mut args: Vec<OsString> = ["--ro-bind", "/", "/"].map(OsString::from).to_vec();
    for (place, how) in &places {
        match how {
            How::Open => args.extend(["--bind".into(), place.into(), place.into()]),
            How::Fixed => args.extend(["--ro-bind".into(), place.into(), place.into()]),
            How::Emptied => args.extend(["--tmpfs".into(), place.into()]),
            How::Shut => args.extend(["--ro-bind".into(), shut.into(), place.into()]),
        }
    }
    // Otherwise a command could write into an emptied folder and take the file for a saved one.
    for (place, _) in places.iter().filter(|(_, how)| *how == How::Emptied) {
        args.extend(["--remount-ro".into(), place.into()]);
    }
    args.extend(["--dev", "/dev", "--proc", "/proc"].map(OsString::from));
    args
}

/// Git runs its hooks and what its config names. The folder itself stays put, so it cannot be swapped.
fn repositories(
    root: &Path,
    found: &Found,
    places: &mut Vec<(PathBuf, How)>,
    stand_ins: &mut StandIns,
) -> io::Result<()> {
    let own = root.join(".git");
    if !own.exists() && !own.is_symlink() {
        stand_ins.folder(&own)?;
        places.push((own, How::Fixed));
    }
    // Of a worktree: its own folder lies in the shared one, and comes later as it lies deeper.
    let outside = git_folders(root);
    for place in found.repositories.iter().chain(&outside) {
        if place.is_file() {
            places.push((place.clone(), How::Fixed));
        }
        if !place.is_dir() || !is_real(place) {
            continue;
        }
        places.push((place.clone(), How::Open));
        for name in GIT_RUNS {
            let part = place.join(name);
            if !part.exists() {
                match name {
                    // Only a worktree has one, and nothing reads it anywhere else.
                    "gitdir" => continue,
                    "commondir" => stand_ins.common_folder(&part)?,
                    _ => stand_ins.folder(&part)?,
                }
            }
            places.push((part, How::Fixed));
        }
    }
    Ok(())
}

fn runs_later(
    root: &Path,
    fence: &Fence,
    places: &mut Vec<(PathBuf, How)>,
    stand_ins: &mut StandIns,
) -> io::Result<()> {
    let is_home = fence.home.canonicalize().is_ok_and(|home| home == root);
    for name in RUNS_LATER {
        let place = root.join(name);
        // A link itself cannot be mounted, only what it leads to.
        if let Ok(real) = place.canonicalize() {
            places.push((real, How::Fixed));
        } else if !place.is_symlink() && (is_home || !HOME_ONLY.contains(&name)) {
            stand_ins.folder(&place)?;
            places.push((place, How::Fixed));
        }
    }
    Ok(())
}

fn closed(place: &Path) -> How {
    if place.is_dir() { How::Emptied } else { How::Shut }
}

fn is_real(place: &Path) -> bool {
    place.canonicalize().is_ok_and(|real| real == place)
}

/// The file that is put over a secret one: empty, and closed to everyone, its owner too.
fn shut_file(own: &Path) -> io::Result<PathBuf> {
    let file = own.join("shut");
    let is_shut = |file: &Path| {
        let data = std::fs::symlink_metadata(file).ok();
        data.is_some_and(|data| data.is_file() && data.len() == 0 && data.permissions().mode() & 0o777 == 0)
    };
    if !is_shut(&file) {
        let _ = std::fs::remove_file(&file);
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o000)
            .open(&file);
        // Another command may have made it in the meantime.
        if made.is_err() && !is_shut(&file) {
            made?;
        }
    }
    Ok(file)
}

/// The folder for what the sandbox itself needs, which only the user can open. It is made when it is missing.
pub(crate) fn own_folder(cache: &Path) -> io::Result<PathBuf> {
    let own = cache.with_file_name("fence");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(own.join("stand-ins"))?;
    let own = own.canonicalize()?;
    if std::fs::metadata(&own)?.uid() != std::fs::metadata(cache)?.uid() {
        return Err(io::Error::other("the folder of the sandbox belongs to somebody else"));
    }
    Ok(own)
}

#[cfg(test)]
mod tests;
