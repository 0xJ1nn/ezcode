//! Append-only JSONL session logs, and the list of saved sessions read from them.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use ez_protocol::{Event, parse_event};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::neighbours::Neighbours;

mod lock;
mod summary;

use lock::{repair_tail, wait_for_writer, with_lock};
use summary::summarize_log;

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
    /// A session with this id already has a log.
    #[error("session `{0}` already exists")]
    Exists(String),
    /// A fork named the same session as its source.
    #[error("cannot fork session `{0}` into itself")]
    Same(String),
    /// A line of a log is not an event.
    #[error("session log {0}, line {1}: {2}")]
    InvalidLine(String, usize, String),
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
    /// What each log said when it was last read, and the stamp it had then.
    known: Arc<Mutex<HashMap<PathBuf, (Stamp, SessionSummary)>>>,
    /// What its sessions change at the same time.
    pub(crate) neighbours: Neighbours,
}

/// Tells whether a log was written to since: its time, length and, on unix, its change time and inode.
#[cfg(unix)]
type Stamp = (SystemTime, u64, i64, i64, u64);

#[cfg(not(unix))]
type Stamp = (SystemTime, u64);

/// The log of one session, open for writing.
#[derive(Debug)]
pub struct SessionLog {
    path: PathBuf,
    file: File,
}

impl SessionLog {
    /// Adds one event as a line of its own under the log lock, so writes never interleave.
    pub fn append(&mut self, event: &Event) -> Result<(), LogError> {
        let mut line = serde_json::to_string(event).map_err(|error| LogError::Encode(error.to_string()))?;
        line.push('\n');
        let SessionLog { path, file } = self;
        let path = path.as_path();
        with_lock(file, path, |file| {
            repair_tail(file, path)?;
            let before = file.seek(SeekFrom::End(0)).map_err(|source| log_io(path, source))?;
            if let Err(source) = file.write_all(line.as_bytes()) {
                let _ = file.set_len(before);
                return Err(log_io(path, source));
            }
            Ok(())
        })
    }
}

impl SessionStore {
    /// Creates a store rooted at `dir`, creating the directory if needed.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, LogError> {
        let dir = dir.into();
        fs::create_dir_all(&dir).map_err(|source| log_io(&dir, source))?;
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

    /// Opens the log of a session for writing, at its end. Refuses one that cannot be read.
    pub fn open_log(&self, session_id: &str) -> Result<SessionLog, LogError> {
        check_id(session_id)?;
        match self.load(session_id) {
            Ok(_) | Err(LogError::Missing(_)) => {}
            Err(error) => return Err(error),
        }
        let path = self.log_path(session_id);
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        // Without locks, append mode is what keeps two writers apart. Windows does not let a file be cut in it.
        options.append(cfg!(unix));
        let mut file = options.open(&path).map_err(|source| log_io(&path, source))?;
        with_lock(&mut file, &path, |file| repair_tail(file, &path))?;
        Ok(SessionLog { path, file })
    }

    /// Loads the events of `session_id`'s log in order. A last line cut short is left out; any other bad line is an error.
    pub fn load(&self, session_id: &str) -> Result<Vec<Event>, LogError> {
        check_id(session_id)?;
        let path = self.log_path(session_id);
        let file = fs::File::open(&path).map_err(|source| match source.kind() {
            ErrorKind::NotFound => LogError::Missing(session_id.to_owned()),
            _ => log_io(&path, source),
        })?;
        wait_for_writer(&file);
        let io = |source| log_io(&path, source);
        let mut reader = BufReader::new(file);
        let mut events = Vec::new();
        let mut line = Vec::new();
        let mut number = 0_usize;
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line).map_err(io)? == 0 {
                break;
            }
            number += 1;
            let complete = line.last() == Some(&b'\n');
            let parsed = match std::str::from_utf8(&line) {
                Ok(text) if text.trim().is_empty() => continue,
                Ok(text) => parse_event(text.trim()).map_err(|error| error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            match parsed {
                Ok(event) => events.push(event),
                Err(_) if !complete => continue,
                Err(reason) => return Err(LogError::InvalidLine(path.display().to_string(), number, reason)),
            }
        }
        Ok(events)
    }

    /// Copies the events of `source_id` into a new session `target_id`.
    pub fn fork(&self, source_id: &str, target_id: &str) -> Result<PathBuf, LogError> {
        check_id(source_id)?;
        check_id(target_id)?;
        if source_id == target_id {
            return Err(LogError::Same(source_id.to_owned()));
        }
        let target = self.log_path(target_id);
        let events = self.load(source_id)?;
        if self.files_dir(target_id).exists() {
            return Err(LogError::Exists(target_id.to_owned()));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|source| {
                if source.kind() == ErrorKind::AlreadyExists {
                    LogError::Exists(target_id.to_owned())
                } else {
                    log_io(&target, source)
                }
            })?;
        let io = |source| log_io(&target, source);
        let written = (|| {
            for event in events {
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
            Ok(())
        })();
        drop(file);
        if let Err(error) = written {
            let _ = fs::remove_file(&target);
            let _ = fs::remove_dir_all(self.files_dir(target_id));
            return Err(error);
        }
        Ok(target)
    }

    /// Deletes a session's log and the file contents kept for it.
    pub fn delete(&self, session_id: &str) -> Result<(), LogError> {
        check_id(session_id)?;
        let _ = fs::remove_dir_all(self.files_dir(session_id));
        let path = self.log_path(session_id);
        if path.exists() {
            fs::remove_file(&path).map_err(|source| log_io(&path, source))?;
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
            #[cfg(unix)]
            let stamp = entry.metadata().ok().and_then(|meta| {
                use std::os::unix::fs::MetadataExt;
                Some((
                    meta.modified().ok()?,
                    meta.len(),
                    meta.ctime(),
                    meta.ctime_nsec(),
                    meta.ino(),
                ))
            });
            #[cfg(not(unix))]
            let stamp = entry
                .metadata()
                .ok()
                .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
            let Some(stamp) = stamp else {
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

fn log_io(path: &Path, source: std::io::Error) -> LogError {
    LogError::Io {
        path: path.display().to_string(),
        source,
    }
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
