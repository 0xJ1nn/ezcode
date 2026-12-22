//! Append-only JSONL session logs and a rebuildable SQLite search index.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use ez_protocol::{Event, parse_event};
use serde::{Deserialize, Serialize};
use thiserror::Error;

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
    /// Serialization error while encoding an event line.
    #[error("cannot encode session event: {0}")]
    Encode(String),
}

/// Returns the default directory storing session JSONL logs and the SQLite index.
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
        Ok(Self { dir })
    }

    /// Returns the JSONL file path for `session_id`.
    pub fn log_path(&self, session_id: &str) -> PathBuf {
        self.dir.join(format!("{session_id}.jsonl"))
    }

    /// Returns the directory that keeps the files `session_id` changed.
    pub fn files_dir(&self, session_id: &str) -> PathBuf {
        self.dir.join(format!("{session_id}.files"))
    }

    /// Appends one event as a single flushed JSONL line.
    pub fn append(&self, session_id: &str, event: &Event) -> Result<(), LogError> {
        let path = self.log_path(session_id);
        let line = serde_json::to_string(event).map_err(|e| LogError::Encode(e.to_string()))?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|source| LogError::Io {
                path: path.display().to_string(),
                source,
            })?;
        writeln!(file, "{line}").map_err(|source| LogError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(())
    }

    /// Loads every valid event from `session_id`'s log in order.
    pub fn load(&self, session_id: &str) -> Result<Vec<Event>, LogError> {
        let path = self.log_path(session_id);
        let file = fs::File::open(&path).map_err(|source| LogError::Io {
            path: path.display().to_string(),
            source,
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

    /// Scans all JSONL logs in the directory and returns summaries newest-first.
    pub fn list(&self) -> Vec<SessionSummary> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
                continue;
            }
            if let Some(summary) = summarize_log(&path) {
                items.push(summary);
            }
        }
        items.sort_by(|a, b| b.active_at.cmp(&a.active_at).then_with(|| b.id.cmp(&a.id)));
        items
    }

    /// Searches sessions by title, folder, or message text, using the SQLite index when available.
    pub fn search(&self, query: &str) -> Vec<SessionSummary> {
        let needle = query.trim().to_ascii_lowercase();
        let all = self.list();
        if needle.is_empty() {
            return all;
        }
        if let Ok(ids) = self.query_sqlite_index(&needle)
            && !ids.is_empty()
        {
            return all.into_iter().filter(|s| ids.contains(&s.id)).collect();
        }
        all.into_iter()
            .filter(|s| {
                s.title.to_ascii_lowercase().contains(&needle)
                    || s.cwd.to_ascii_lowercase().contains(&needle)
                    || s.model.to_ascii_lowercase().contains(&needle)
                    || fs::read_to_string(&s.path).is_ok_and(|raw| raw.to_ascii_lowercase().contains(&needle))
            })
            .collect()
    }

    /// Rebuilds `index.sqlite` from every JSONL log using the system `sqlite3` CLI when present.
    pub fn rebuild_index(&self) -> Result<bool, LogError> {
        let db = self.dir.join("index.sqlite");
        if db.exists() {
            let _ = fs::remove_file(&db);
        }
        let mut sql = String::from(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT, cwd TEXT, model TEXT, started_at TEXT, turns INTEGER, body TEXT);\n",
        );
        for summary in self.list() {
            let body = fs::read_to_string(&summary.path).unwrap_or_default();
            sql.push_str(&format!(
                "INSERT INTO sessions VALUES ({}, {}, {}, {}, {}, {}, {});\n",
                sql_quote(&summary.id),
                sql_quote(&summary.title),
                sql_quote(&summary.cwd),
                sql_quote(&summary.model),
                sql_quote(&summary.started_at),
                summary.turns,
                sql_quote(&body),
            ));
        }
        let Ok(mut child) = Command::new("sqlite3")
            .arg(&db)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            return Ok(false);
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(sql.as_bytes());
        }
        Ok(child.wait().is_ok_and(|status| status.success()))
    }

    fn query_sqlite_index(&self, needle: &str) -> Result<Vec<String>, ()> {
        let db = self.dir.join("index.sqlite");
        if !db.exists() {
            return Err(());
        }
        let pattern = format!("%{}%", needle.replace('\'', "''"));
        let sql = format!(
            "SELECT id FROM sessions WHERE lower(title) LIKE '{pattern}' OR lower(cwd) LIKE '{pattern}' OR lower(body) LIKE '{pattern}';"
        );
        let output = Command::new("sqlite3").arg(&db).arg(sql).output().map_err(|_| ())?;
        if !output.status.success() {
            return Err(());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(text
            .lines()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect())
    }
}

fn sql_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''").replace('\0', ""))
}

/// What only the lines a summary needs hold. Reading just those is what keeps a long list fast. Inside a
/// text the quotes would be escaped, so no message can pass for one.
const TOLD: [&str; 3] = [
    r#""type":"session.started""#,
    r#""type":"message.user""#,
    r#""type":"model.switched""#,
];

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
