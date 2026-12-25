//! Append-only JSONL session logs, and the list of saved sessions read from them.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use ez_protocol::{Event, parse_event};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::neighbours::Neighbours;

/// Summary metadata extracted from one session JSONL log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// Unique session identifier.
    pub id: String,
    /// Human-readable title (defaults to first user prompt excerpt).
    pub title: String,
    /// Working directory recorded in `session.started`.
    pub cwd: String,
    /// Active provider/model label.
    pub model: String,
    /// Timestamp from `session.started`.
    pub started_at: String,
    /// Total user messages recorded.
    pub turns: u64,
    /// When it was last written to, in seconds since 1970.
    pub active_at: u64,
    /// Absolute path to the `.jsonl` log file.
    pub path: PathBuf,
}

/// Errors raised while reading, appending, or indexing session logs.
#[derive(Debug, Error)]
pub enum LogError {
    /// Filesystem failure on the session directory or log file.
    #[error("session log error for {path}: {source}")]
    Io {
        /// Affected path.
        path: String,
        /// Underlying OS error.
        source: std::io::Error,
    },
    /// No session with this id was saved.
    #[error("there is no session `{0}`")]
    Missing(String),
    /// The session id is not a safe name inside the sessions folder.
    #[error("invalid session id `{0}`")]
    InvalidId(String),
    /// Serialization error while encoding an event line.
    #[error("cannot encode session event: {0}")]
    Encode(String),
}

/// True when `id` can name a log inside the sessions folder without leaving it.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && !id.contains("..")
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

fn check_id(id: &str) -> Result<(), LogError> {
    if valid_id(id) {
        Ok(())
    } else {
        Err(LogError::InvalidId(id.to_owned()))
    }
}

/// Returns the default directory storing session JSONL logs.
pub fn default_sessions_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("ezcode").join("sessions"))
}

/// Manages append-only JSONL logs under one directory.
#[derive(Debug, Clone)]
pub struct SessionStore {
    dir: PathBuf,
    /// What each log said when it was last read, and the size and time it had then.
    known: Arc<Mutex<HashMap<PathBuf, (Stamp, SessionSummary)>>>,
    /// What its sessions change at the same time.
    pub(crate) neighbours: Neighbours,
}

/// Tells whether a log was written to since: its time and its length.
type Stamp = (SystemTime, u64);

/// The log of one session, open for writing.
#[derive(Debug)]
pub struct SessionLog {
    path: PathBuf,
    file: File,
}

impl SessionLog {
    /// Adds one event as a line of its own, in one write, so a crash never leaves half of two.
    pub fn append(&mut self, event: &Event) -> Result<(), LogError> {
        let mut line = serde_json::to_string(event).map_err(|error| LogError::Encode(error.to_string()))?;
        line.push('\n');
        self.file.write_all(line.as_bytes()).map_err(|source| LogError::Io {
            path: self.path.display().to_string(),
            source,
        })
    }
}

impl SessionStore {
    /// Creates a store rooted at `dir`, creating the directory if needed.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, LogError> {
        let dir = dir.into();
        fs::create_dir_all(&dir).map_err(|source| LogError::Io {
            path: dir.display().to_string(),
            source,
        })?;
        keep_private(&dir);
        Ok(Self {
            dir,
            known: Arc::default(),
            neighbours: Neighbours::default(),
        })
    }

    /// Returns the JSONL file path for `session_id`.
    pub fn log_path(&self, session_id: &str) -> PathBuf {
        self.dir.join(format!("{session_id}.jsonl"))
    }

    /// Returns the directory that keeps the files `session_id` changed.
    pub fn files_dir(&self, session_id: &str) -> PathBuf {
        self.dir.join(format!("{session_id}.files"))
    }

    /// Where the shadows of the projects are, which tell what a command changed.
    pub(crate) fn shadow_dir(&self) -> PathBuf {
        self.dir.join("shadow")
    }

    /// Opens the log of a session for writing, at its end.
    pub fn open_log(&self, session_id: &str) -> Result<SessionLog, LogError> {
        check_id(session_id)?;
        let path = self.log_path(session_id);
        let file = OpenOptions::new().create(true).append(true).open(&path);
        let file = file.map_err(|source| LogError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(SessionLog { path, file })
    }

    /// Loads every valid event from `session_id`'s log in order.
    pub fn load(&self, session_id: &str) -> Result<Vec<Event>, LogError> {
        check_id(session_id)?;
        let path = self.log_path(session_id);
        let file = fs::File::open(&path).map_err(|source| match source.kind() {
            ErrorKind::NotFound => LogError::Missing(session_id.to_owned()),
            _ => LogError::Io {
                path: path.display().to_string(),
                source,
            },
        })?;
        let mut events = Vec::new();
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|source| LogError::Io {
                path: path.display().to_string(),
                source,
            })?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(event) = parse_event(trimmed) {
                events.push(event);
            }
        }
        Ok(events)
    }

    /// Copies the events of `source_id` into a new session `target_id`.
    pub fn fork(&self, source_id: &str, target_id: &str) -> Result<PathBuf, LogError> {
        check_id(source_id)?;
        check_id(target_id)?;
        let io = |source: std::io::Error| LogError::Io {
            path: self.log_path(target_id).display().to_string(),
            source,
        };
        let mut file = fs::File::create(self.log_path(target_id)).map_err(io)?;
        for event in self.load(source_id)? {
            let mut value = serde_json::to_value(event).map_err(|error| LogError::Encode(error.to_string()))?;
            value["session_id"] = target_id.into();
            writeln!(file, "{value}").map_err(io)?;
        }
        if let Ok(kept) = fs::read_dir(self.files_dir(source_id)) {
            fs::create_dir_all(self.files_dir(target_id)).map_err(io)?;
            for entry in kept.flatten() {
                fs::copy(entry.path(), self.files_dir(target_id).join(entry.file_name())).map_err(io)?;
            }
        }
        Ok(self.log_path(target_id))
    }

    /// Deletes a session's log and the file contents kept for it.
    pub fn delete(&self, session_id: &str) -> Result<(), LogError> {
        check_id(session_id)?;
        let _ = fs::remove_dir_all(self.files_dir(session_id));
        let path = self.log_path(session_id);
        if path.exists() {
            fs::remove_file(&path).map_err(|source| LogError::Io {
                path: path.display().to_string(),
                source,
            })?;
        }
        Ok(())
    }

    /// Lists the saved sessions, the last used first. Only logs written to since the last call are read.
    pub fn list(&self) -> Vec<SessionSummary> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut now = HashMap::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|kind| kind != "jsonl") {
                continue;
            }
            let Ok(stamp) = entry.metadata().and_then(|meta| Ok((meta.modified()?, meta.len()))) else {
                continue;
            };
            let same = known.remove(&path).filter(|(seen, _)| *seen == stamp);
            let summary = same.map(|(_, summary)| summary).or_else(|| summarize_log(&path));
            if let Some(summary) = summary {
                now.insert(path, (stamp, summary));
            }
        }
        *known = now;
        let mut items: Vec<SessionSummary> = known.values().map(|(_, summary)| summary.clone()).collect();
        items.sort_by(|a, b| b.active_at.cmp(&a.active_at).then_with(|| b.id.cmp(&a.id)));
        items
    }
}

/// What only the lines a summary needs hold. Reading just those is what keeps a long list fast. Inside a
/// text the quotes would be escaped, so no message can pass for one.
const TOLD: [&str; 3] = [r#""session.started""#, r#""message.user""#, r#""model.switched""#];

fn summarize_log(path: &Path) -> Option<SessionSummary> {
    let id = path.file_stem()?.to_string_lossy().into_owned();
    let file = fs::File::open(path).ok()?;
    let written = file.metadata().and_then(|meta| meta.modified()).ok()?;
    let active_at = written
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |age| age.as_secs());
    let mut cwd = String::new();
    let mut model = String::new();
    let mut started_at = String::new();
    let mut title = String::new();
    let mut turns = 0_u64;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if !TOLD.iter().any(|kind| line.contains(kind)) {
            continue;
        }
        let Ok(event) = parse_event(line.trim()) else {
            continue;
        };
        match event {
            Event::SessionStarted {
                cwd: c, model: m, at, ..
            } => {
                cwd = c;
                model = format!("{}/{}", m.provider, m.id);
                started_at = at;
            }
            Event::ModelSwitched { model: m, .. } => model = format!("{}/{}", m.provider, m.id),
            Event::MessageUser { text, .. } => {
                turns += 1;
                if title.is_empty() {
                    title = text.lines().next().unwrap_or("session").chars().take(48).collect();
                }
            }
            Event::ThinkingDelta { .. }
            | Event::MessageDelta { .. }
            | Event::MessageDone { .. }
            | Event::ReplyKept { .. }
            | Event::Status { .. }
            | Event::ToolCall { .. }
            | Event::ToolResultEvent { .. }
            | Event::SessionError { .. }
            | Event::SessionRetrying { .. }
            | Event::TurnStopped { .. }
            | Event::SessionRewound { .. }
            | Event::SessionCompacted { .. }
            | Event::FilesChanged { .. } => {}
        }
    }
    if title.is_empty() {
        title = id.clone();
    }
    Some(SessionSummary {
        id,
        title,
        cwd,
        model,
        started_at,
        turns,
        active_at,
        path: path.to_path_buf(),
    })
}

/// Closes the folder to other users of this computer: a session holds code, output and what was typed.
fn keep_private(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = dir;
}
