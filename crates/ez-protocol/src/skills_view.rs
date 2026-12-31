//! The skills of a folder as a window shows them, and what it can ask about them.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Which skills a window means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillsOf {
    /// Those the folder has.
    Folder,
    /// Those of the repository that was fetched last.
    Repository,
}

/// What a window wants to know or do about the skills of a folder. Names are those of the skills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillsAsk {
    /// List them.
    List,
    /// Fetch a repository, `owner/repo` on GitHub or anything git takes, and list what is in it.
    Fetch(String),
    /// Read a file of one; its `SKILL.md` when none is named.
    Read {
        /// Where the skill is.
        of: SkillsOf,
        /// Its name.
        name: String,
        /// The file, as it was listed.
        file: Option<String>,
    },
    /// Install these from the repository that was fetched last.
    Add(Vec<String>),
    /// Fetch the repository an installed one is from, and compare.
    Compare(String),
    /// Take the update that was compared last.
    Update(String),
    /// Delete an installed one.
    Remove(String),
}

/// Where an installed skill is from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillOrigin {
    /// Its repository.
    pub address: String,
    /// The commit its files are from.
    pub commit: String,
    /// Whether the user has changed its files since.
    pub is_changed: bool,
}

/// One skill in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRow {
    /// Its name.
    pub name: String,
    /// What it is for and when to use it.
    pub description: String,
    /// Its folder, or its file when it is a command.
    pub path: PathBuf,
    /// Where it is from, when ez has installed it.
    pub origin: Option<SkillOrigin>,
}

/// One skill in a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundSkill {
    /// Its name.
    pub name: String,
    /// What it is for and when to use it.
    pub description: String,
    /// All its files.
    pub files: Vec<String>,
    /// Why it cannot be installed, when it cannot.
    pub refused: Option<String>,
}

/// What a window hears about the skills of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillsNews {
    /// All of them.
    List(Vec<SkillRow>),
    /// What is in a repository.
    Found {
        /// The repository.
        address: String,
        /// The commit it is at.
        commit: String,
        /// Its skills.
        skills: Vec<FoundSkill>,
    },
    /// What a file of a skill says.
    Text {
        /// The skill's name.
        name: String,
        /// All its files.
        files: Vec<String>,
        /// The one this is.
        file: String,
        /// Its text.
        text: String,
    },
    /// What an update would change.
    Difference {
        /// The skill's name.
        name: String,
        /// The commit it is from now.
        from: String,
        /// The commit it would be from.
        to: String,
        /// The change as a diff. Empty when it is up to date.
        text: String,
        /// Whether the update replaces a change of the user's own.
        is_changed: bool,
    },
    /// What was asked did not work, for this reason.
    Failed(String),
}
