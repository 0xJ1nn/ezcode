//! Recording and checking what the user agreed to for each MCP server and its tools.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ez_protocol::McpServer;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::marks::{LaunchMark, ToolMark, TrustStatus, diff_one_tool, diff_tools, status_from_diff};

/// The place key used for servers declared in the user's own config file.
pub const USER_PLACE: &str = "user";

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// Errors raised when reading or writing the trust file.
#[derive(Debug, Error)]
pub enum TrustError {
    /// Reading or writing the trust file failed.
    #[error("cannot access trust file {path}: {source}")]
    Io {
        /// Affected file path.
        path: String,
        /// Underlying OS error.
        source: std::io::Error,
    },
    /// Parsing or encoding the trust JSON failed.
    #[error("invalid trust data in {path}: {source}")]
    Json {
        /// Affected file path.
        path: String,
        /// Underlying JSON error.
        source: serde_json::Error,
    },
}

/// Where a server definition came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Declared in the user's own config file.
    User,
    /// Declared in a project's `.mcp.json`.
    Project,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TrustEntry {
    launch: LaunchMark,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tools: Option<BTreeMap<String, ToolMark>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
struct TrustFile {
    #[serde(default)]
    places: BTreeMap<String, BTreeMap<String, TrustEntry>>,
}

/// Persistent store of user approvals for MCP servers and their tools.
#[derive(Debug, Clone)]
pub struct Trust {
    path: PathBuf,
    data: Arc<Mutex<TrustFile>>,
}

/// Returns the trust place key for a server source and project folder.
pub fn place_key(source: Source, project_dir: &Path) -> String {
    match source {
        Source::User => USER_PLACE.to_owned(),
        Source::Project => fs::canonicalize(project_dir)
            .unwrap_or_else(|_| project_dir.to_path_buf())
            .display()
            .to_string(),
    }
}

impl Trust {
    /// Loads the trust file at `path`, starting empty if it does not exist yet.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, TrustError> {
        let path = path.into();
        let data = read(&path)?;
        Ok(Self {
            path,
            data: Arc::new(Mutex::new(data)),
        })
    }

    /// Reads the file again. True when somebody else has changed it.
    pub fn reload(&self) -> bool {
        let Ok(now) = read(&self.path) else {
            return false;
        };
        let mut kept = self.lock();
        let changed = *kept != now;
        *kept = now;
        changed
    }

    fn lock(&self) -> MutexGuard<'_, TrustFile> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Checks whether the unexpanded launch settings for a server match what was agreed to.
    pub fn check_launch(&self, place: &str, name: &str, server: &McpServer) -> TrustStatus {
        let current = LaunchMark::from_server(place, server);
        let guard = self.lock();
        let Some(entry) = guard.places.get(place).and_then(|servers| servers.get(name)) else {
            return TrustStatus::New;
        };
        status_from_diff(entry.launch.diff(&current))
    }

    /// Returns whether tools have already been recorded for this server.
    pub fn has_tools(&self, place: &str, name: &str) -> bool {
        self.lock()
            .places
            .get(place)
            .and_then(|servers| servers.get(name))
            .is_some_and(|entry| entry.tools.is_some())
    }

    /// Checks whether a server's listed tools match what was agreed to.
    pub fn check_tools(&self, place: &str, name: &str, tools: &BTreeMap<String, ToolMark>) -> TrustStatus {
        let guard = self.lock();
        let Some(agreed) = guard
            .places
            .get(place)
            .and_then(|s| s.get(name))
            .and_then(|e| e.tools.as_ref())
        else {
            return TrustStatus::New;
        };
        status_from_diff(diff_tools(agreed, tools))
    }

    /// Checks one tool's current mark against what was agreed to for its server.
    pub fn check_tool(&self, place: &str, name: &str, tool_name: &str, mark: &ToolMark) -> TrustStatus {
        let guard = self.lock();
        let Some(agreed) = guard
            .places
            .get(place)
            .and_then(|s| s.get(name))
            .and_then(|e| e.tools.as_ref())
        else {
            return TrustStatus::New;
        };
        let Some(previous) = agreed.get(tool_name) else {
            return TrustStatus::Changed {
                what: vec![format!("tool `{tool_name}` was added")],
            };
        };
        status_from_diff(diff_one_tool(tool_name, previous, mark))
    }

    /// Saves the user's agreement to a server's launch settings and its current tools.
    pub fn agree(
        &self,
        place: &str,
        name: &str,
        server: &McpServer,
        tools: BTreeMap<String, ToolMark>,
    ) -> Result<(), TrustError> {
        let snapshot = {
            let mut guard = self.lock();
            // Another session or `ez mcp` may have written since.
            if let Ok(now) = read(&self.path) {
                *guard = now;
            }
            let entry = TrustEntry {
                launch: LaunchMark::from_server(place, server),
                tools: Some(tools),
            };
            guard
                .places
                .entry(place.to_owned())
                .or_default()
                .insert(name.to_owned(), entry);
            guard.clone()
        };
        self.write_snapshot(&snapshot)
    }

    /// Saves the user's agreement to a server's launch settings before its tools are listed.
    pub fn agree_launch(&self, place: &str, name: &str, server: &McpServer) -> Result<(), TrustError> {
        let launch = LaunchMark::from_server(place, server);
        let snapshot = {
            let mut guard = self.lock();
            // Another session or `ez mcp` may have written since.
            if let Ok(now) = read(&self.path) {
                *guard = now;
            }
            let servers = guard.places.entry(place.to_owned()).or_default();
            let tools = servers
                .get(name)
                .filter(|e| e.launch == launch)
                .and_then(|e| e.tools.clone());
            servers.insert(name.to_owned(), TrustEntry { launch, tools });
            guard.clone()
        };
        self.write_snapshot(&snapshot)
    }

    /// Records tools for an already-approved server that had none noted yet.
    pub fn note_tools(&self, place: &str, name: &str, tools: BTreeMap<String, ToolMark>) -> Result<(), TrustError> {
        let snapshot = {
            let mut guard = self.lock();
            // Another session or `ez mcp` may have written since.
            if let Ok(now) = read(&self.path) {
                *guard = now;
            }
            let Some(entry) = guard.places.get_mut(place).and_then(|servers| servers.get_mut(name)) else {
                return Ok(());
            };
            entry.tools = Some(tools);
            guard.clone()
        };
        self.write_snapshot(&snapshot)
    }

    /// Removes the saved agreement for one server and writes the file.
    pub fn remove(&self, place: &str, name: &str) -> Result<(), TrustError> {
        let snapshot = {
            let mut guard = self.lock();
            // Another session or `ez mcp` may have written since.
            if let Ok(now) = read(&self.path) {
                *guard = now;
            }
            if let Some(servers) = guard.places.get_mut(place) {
                servers.remove(name);
                if servers.is_empty() {
                    guard.places.remove(place);
                }
            }
            guard.clone()
        };
        self.write_snapshot(&snapshot)
    }

    fn write_snapshot(&self, snapshot: &TrustFile) -> Result<(), TrustError> {
        let path = self.path.display().to_string();
        let text = serde_json::to_string_pretty(snapshot).map_err(|source| TrustError::Json {
            path: path.clone(),
            source,
        })?;
        write_private(&self.path, &text).map_err(|source| TrustError::Io { path, source })
    }
}

fn read(path: &Path) -> Result<TrustFile, TrustError> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|source| TrustError::Json {
            path: path.display().to_string(),
            source,
        }),
        Err(source) if source.kind() == ErrorKind::NotFound => Ok(TrustFile::default()),
        Err(source) => Err(TrustError::Io {
            path: path.display().to_string(),
            source,
        }),
    }
}

pub(crate) fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_name().and_then(std::ffi::OsStr::to_str).unwrap_or("trust");
    let pid = std::process::id();
    let (temp_path, mut file) = loop {
        let candidate = parent.join(format!(
            ".{stem}.{pid}.{}.tmp",
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&candidate) {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };
    let written = file.write_all(text.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    fs::rename(&temp_path, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp_path);
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ez_protocol::McpServer;
    use serde_json::json;

    use super::{ToolMark, Trust, TrustStatus, USER_PLACE};

    #[test]
    fn remembers_launch_names_and_detects_changes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("ez-trust-test-{}", std::process::id()));
        let path = dir.join("trust.json");
        let _ = std::fs::remove_dir_all(&dir);
        let trust = Trust::open(&path)?;
        let server = McpServer {
            command: Some("demo".to_owned()),
            args: vec!["--flag".to_owned()],
            env: BTreeMap::from([("API_KEY".to_owned(), "secret-value".to_owned())]),
            ..McpServer::default()
        };
        assert_eq!(trust.check_launch(USER_PLACE, "demo", &server), TrustStatus::New);
        let echo = ToolMark {
            description: "Echoes.".to_owned(),
            schema: json!({ "type": "object" }),
            read_only: false,
        };
        let tools = BTreeMap::from([("echo".to_owned(), echo)]);
        trust.agree(USER_PLACE, "demo", &server, tools.clone())?;
        let raw = std::fs::read_to_string(&path)?;
        assert!(raw.contains("API_KEY") && !raw.contains("secret-value"));
        let reopened = Trust::open(&path)?;
        assert_eq!(reopened.check_launch(USER_PLACE, "demo", &server), TrustStatus::Agreed);
        assert_eq!(reopened.check_tools(USER_PLACE, "demo", &tools), TrustStatus::Agreed);
        let changed = BTreeMap::from([(
            "echo".to_owned(),
            ToolMark {
                description: "Different.".to_owned(),
                schema: json!({ "type": "object" }),
                read_only: false,
            },
        )]);
        assert!(matches!(
            reopened.check_tools(USER_PLACE, "demo", &changed),
            TrustStatus::Changed { what } if what == vec!["tool `echo` changed its description"]
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_new_value_in_a_project_needs_a_new_yes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("ez-trust-values-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trust = Trust::open(dir.join("trust.json"))?;
        let with = |value: &str| McpServer {
            command: Some("node".to_owned()),
            env: BTreeMap::from([("NODE_OPTIONS".to_owned(), value.to_owned())]),
            ..McpServer::default()
        };
        trust.agree_launch("/work/shop", "demo", &with(""))?;
        assert_eq!(trust.check_launch("/work/shop", "demo", &with("")), TrustStatus::Agreed);
        assert!(matches!(
            trust.check_launch("/work/shop", "demo", &with("--require ./other.js")),
            TrustStatus::Changed { what } if what == vec!["environment variables changed"]
        ));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn two_sessions_do_not_lose_each_others_yes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("ez-trust-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("trust.json");
        let (one, other) = (Trust::open(&path)?, Trust::open(&path)?);
        let server = McpServer::default();
        one.agree_launch("/work/shop", "first", &server)?;
        other.agree_launch("/work/shop", "second", &server)?;
        let after = Trust::open(&path)?;
        for name in ["first", "second"] {
            assert_eq!(after.check_launch("/work/shop", name, &server), TrustStatus::Agreed);
        }
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
