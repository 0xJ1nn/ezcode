//! The skills installed from repositories: where each comes from, and what its files were.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::find::Skill;
use crate::source::{Address, Checkout, OwnFolder, git};

/// The file that remembers them, beside them, so that it moves with the user's config.
const LIST: &str = ".installed.json";

/// Why a skill was not installed, changed or removed.
#[derive(Debug, Error)]
pub enum InstallError {
    /// The address is empty or reads like an option.
    #[error("`{0}` is no address of a repository; write owner/repo or a git address, and #branch or #commit after it")]
    Address(String),
    /// Git is not there.
    #[error("this needs git, which did not start: {0}")]
    NoGit(#[source] io::Error),
    /// Git said no.
    #[error("git: {0}")]
    Git(String),
    /// A file could not be read or written.
    #[error("{path}: {source}")]
    File {
        /// The file.
        path: String,
        /// What went wrong.
        source: io::Error,
    },
    /// The list of installed skills is damaged.
    #[error("{path} is damaged: {source}")]
    List {
        /// The list.
        path: String,
        /// What went wrong.
        source: serde_json::Error,
    },
    /// Something in a skill is neither a file nor a folder.
    #[error("{0} is a link or something else that is no file. A link can lead to any file, so this skill is refused")]
    NoFile(String),
    /// The user has a skill of this name that was not installed.
    #[error("there is already a skill {name} of your own in {folder}")]
    Taken {
        /// Its name.
        name: String,
        /// Where it is.
        folder: String,
    },
    /// Nothing was installed under this name.
    #[error("no skill {0} was installed with ez skills add")]
    Unknown(String),
}

impl InstallError {
    pub(crate) fn at(path: &Path) -> impl FnOnce(io::Error) -> Self + use<> {
        let path = path.display().to_string();
        move |source| Self::File { path, source }
    }
}

/// Where an installed skill comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// The repository.
    #[serde(flatten)]
    pub address: Address,
    /// The commit its files are from.
    pub commit: String,
    /// Its files, each with the id git gives its content.
    files: BTreeMap<String, String>,
}

/// The skills installed into one folder.
#[derive(Debug, Clone)]
pub struct Installed {
    folder: PathBuf,
}

impl Installed {
    /// Those in the `skills` folder beside the user's config.
    pub fn new(config: &Path) -> Self {
        Self {
            folder: config.join("skills"),
        }
    }

    /// Where each skill comes from, by name.
    pub fn all(&self) -> Result<BTreeMap<String, Origin>, InstallError> {
        let list = self.folder.join(LIST);
        match std::fs::read(&list) {
            Ok(text) => serde_json::from_slice(&text).map_err(|source| InstallError::List {
                path: list.display().to_string(),
                source,
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(InstallError::at(&list)(error)),
        }
    }

    /// Whether `skill` could go in: a name that is free, or that of one installed before.
    pub fn check(&self, skill: &Skill) -> Result<(), InstallError> {
        let folder = self.folder.join(&skill.name);
        if folder.symlink_metadata().is_ok() && !self.all()?.contains_key(&skill.name) {
            return Err(InstallError::Taken {
                name: skill.name.clone(),
                folder: folder.display().to_string(),
            });
        }
        Ok(())
    }

    /// Puts `skill` in, in place of the one installed under its name before.
    pub fn put(&self, checkout: &Checkout, skill: &Skill) -> Result<(), InstallError> {
        self.check(skill)?;
        let origin = Origin {
            address: checkout.address.clone(),
            commit: checkout.commit.clone(),
            files: contents(&skill.folder)?,
        };
        // Hidden folders are no skills, so nobody meets one that is half there.
        let new = self.folder.join(format!(".{}.new", skill.name));
        let old = self.folder.join(format!(".{}.old", skill.name));
        for left in [&new, &old] {
            clear(left)?;
        }
        copy(&skill.folder, &new)?;
        let place = self.folder.join(&skill.name);
        if place.exists() {
            std::fs::rename(&place, &old).map_err(InstallError::at(&place))?;
        }
        if let Err(error) = std::fs::rename(&new, &place) {
            let _ = std::fs::rename(&old, &place);
            return Err(InstallError::at(&place)(error));
        }
        let mut all = self.all()?;
        all.insert(skill.name.clone(), origin);
        self.keep(&all)?;
        clear(&old)
    }

    /// Whether `skill` is in the folder of these, and not one of another folder with the same name.
    pub fn holds(&self, skill: &Skill) -> bool {
        self.folder
            .canonicalize()
            .is_ok_and(|folder| skill.folder.starts_with(folder))
    }

    /// Whether the files of an installed skill are no longer those that were installed.
    pub fn is_changed(&self, name: &str) -> Result<bool, InstallError> {
        let origin = self.origin(name)?;
        let folder = self.folder.join(name);
        if !folder.exists() {
            return Ok(true);
        }
        match contents(&folder) {
            Ok(files) => Ok(files != origin.files),
            Err(InstallError::NoFile(_)) => Ok(true),
            Err(error) => Err(error),
        }
    }

    /// What would change with `skill` in place of the one installed under its name. Empty when nothing would.
    pub fn difference(&self, skill: &Skill) -> Result<String, InstallError> {
        let folder = OwnFolder::new()?;
        let before = self.folder.join(&skill.name);
        if before.exists() {
            copy(&before, &folder.0.join("installed"))?;
        } else {
            std::fs::create_dir(folder.0.join("installed")).map_err(InstallError::at(&folder.0))?;
        }
        copy(&skill.folder, &folder.0.join("new"))?;
        let diff = [
            "diff",
            "--no-index",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-prefix",
            "--",
            "installed",
            "new",
        ];
        git(&folder.0, &diff, "")
    }

    /// Deletes an installed skill.
    pub fn remove(&self, name: &str) -> Result<(), InstallError> {
        let mut all = self.all()?;
        if all.remove(name).is_none() {
            return Err(InstallError::Unknown(name.to_owned()));
        }
        clear(&self.folder.join(name))?;
        self.keep(&all)
    }

    /// Where the installed skill `name` comes from.
    pub fn origin(&self, name: &str) -> Result<Origin, InstallError> {
        let found = self.all()?.remove(name);
        found.ok_or_else(|| InstallError::Unknown(name.to_owned()))
    }

    fn keep(&self, all: &BTreeMap<String, Origin>) -> Result<(), InstallError> {
        let (list, new) = (self.folder.join(LIST), self.folder.join(".installed.new"));
        let text = serde_json::to_string_pretty(all).map_err(|source| InstallError::List {
            path: list.display().to_string(),
            source,
        })?;
        std::fs::write(&new, text + "\n").map_err(InstallError::at(&new))?;
        std::fs::rename(&new, &list).map_err(InstallError::at(&list))
    }
}

/// The files of a skill by their path in its folder, with `/` on every system. A link or anything else that is no
/// file is an error, so that nothing in a skill stays unseen.
pub fn files_of(folder: &Path) -> Result<Vec<String>, InstallError> {
    let mut found = Vec::new();
    let mut open = vec![(folder.to_path_buf(), String::new())];
    while let Some((dir, before)) = open.pop() {
        for entry in std::fs::read_dir(&dir).map_err(InstallError::at(&dir))? {
            let entry = entry.map_err(InstallError::at(&dir))?;
            let kind = entry.file_type().map_err(InstallError::at(&dir))?;
            let name = format!("{before}{}", entry.file_name().to_string_lossy());
            if kind.is_dir() {
                // A skill can be the whole repository.
                if name != ".git" {
                    open.push((entry.path(), format!("{name}/")));
                }
            } else if kind.is_file() && !name.contains('\n') {
                found.push(name);
            } else {
                return Err(InstallError::NoFile(name));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn contents(folder: &Path) -> Result<BTreeMap<String, String>, InstallError> {
    let files = files_of(folder)?;
    let ids = git(
        folder,
        &["hash-object", "--no-filters", "--stdin-paths"],
        &files.join("\n"),
    )?;
    Ok(files.into_iter().zip(ids.lines().map(str::to_owned)).collect())
}

fn copy(from: &Path, to: &Path) -> Result<(), InstallError> {
    std::fs::create_dir_all(to).map_err(InstallError::at(to))?;
    for file in files_of(from)? {
        let place = to.join(&file);
        if let Some(folder) = place.parent() {
            std::fs::create_dir_all(folder).map_err(InstallError::at(folder))?;
        }
        std::fs::copy(from.join(&file), &place).map_err(InstallError::at(&place))?;
    }
    Ok(())
}

fn clear(folder: &Path) -> Result<(), InstallError> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(InstallError::at(folder)(error)),
        _ => Ok(()),
    }
}
