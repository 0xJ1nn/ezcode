//! Reading a project's `.mcp.json` file and expanding `${VAR}` references.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ez_protocol::{McpServer, McpSignIn};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

/// File name read from a project root for MCP server definitions.
pub const PROJECT_MCP_FILE: &str = ".mcp.json";

/// Errors raised when reading or parsing a project's `.mcp.json`.
#[derive(Debug, Error)]
pub enum ProjectFileError {
    /// Reading `.mcp.json` failed.
    #[error("cannot read {path}: {source}")]
    Io {
        /// Path that could not be read.
        path: String,
        /// Underlying OS error.
        source: std::io::Error,
    },
    /// Parsing `.mcp.json` as JSON failed.
    #[error("invalid JSON in {path}: {source}")]
    Parse {
        /// Path that contained invalid JSON.
        path: String,
        /// Underlying JSON parse error.
        source: serde_json::Error,
    },
}

/// One server entry from `.mcp.json` that could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedServer {
    /// Name of the skipped server entry.
    pub name: String,
    /// Why the entry was skipped.
    pub reason: String,
}

/// Servers loaded from a project's `.mcp.json`, plus any skipped entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectFile {
    /// The folder the file is in, where its servers start. Empty without a file.
    pub folder: PathBuf,
    /// Supported MCP server definitions, keyed by server name.
    pub servers: BTreeMap<String, McpServer>,
    /// Entries skipped because their transport or settings are unsupported.
    pub skipped: Vec<SkippedServer>,
}

#[derive(Debug, Default, Deserialize)]
struct RawProjectFile {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, RawServer>,
}

#[derive(Debug, Default, Deserialize)]
struct RawServer {
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    url: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    /// Other programs keep settings of their own here, which are no reason to skip the server.
    oauth: Option<Value>,
    #[serde(default)]
    disabled: bool,
}

/// What a project can say about signing in. A secret is not one of them.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawSignIn {
    #[serde(alias = "clientId")]
    client_id: Option<String>,
    #[serde(alias = "callbackPort")]
    callback_port: Option<u16>,
    scopes: RawScopes,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawScopes {
    Line(String),
    List(Vec<String>),
}

impl Default for RawScopes {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl From<RawSignIn> for McpSignIn {
    fn from(raw: RawSignIn) -> Self {
        Self {
            client_id: raw.client_id,
            client_secret: None,
            callback_port: raw.callback_port,
            scopes: match raw.scopes {
                RawScopes::Line(line) => line.split_whitespace().map(str::to_owned).collect(),
                RawScopes::List(list) => list,
            },
        }
    }
}

/// Reads the nearest `.mcp.json` from `cwd` up to the repository's top, or only the one in `cwd` outside a
/// repository. Without a file the result is empty.
pub fn read_project_file(cwd: &Path) -> Result<ProjectFile, ProjectFileError> {
    let top = cwd.ancestors().position(ez_protocol::repository::is_repository);
    let mut folders = cwd.ancestors().take(top.map_or(1, |at| at + 1));
    // While a command runs in the sandbox on Linux, an empty folder can stand where a project has no such file.
    let Some(folder) = folders.find(|dir| dir.join(PROJECT_MCP_FILE).is_file()) else {
        return Ok(ProjectFile::default());
    };
    let path = folder.join(PROJECT_MCP_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(source) => {
            return Err(ProjectFileError::Io {
                path: path.display().to_string(),
                source,
            });
        }
    };
    let mut file = parse_project_file(&text, &path.display().to_string())?;
    file.folder = folder.to_path_buf();
    Ok(file)
}

fn parse_project_file(text: &str, path: &str) -> Result<ProjectFile, ProjectFileError> {
    let raw: RawProjectFile = serde_json::from_str(text).map_err(|source| ProjectFileError::Parse {
        path: path.to_owned(),
        source,
    })?;
    let mut loaded = ProjectFile::default();
    for (name, entry) in raw.mcp_servers {
        match convert_server(entry) {
            Ok(server) => {
                loaded.servers.insert(name, server);
            }
            Err(reason) => {
                loaded.skipped.push(SkippedServer { name, reason });
            }
        }
    }
    Ok(loaded)
}

fn convert_server(raw: RawServer) -> Result<McpServer, String> {
    match raw.kind.as_deref() {
        None => {}
        Some("stdio") => {
            if raw.command.is_none() {
                return Err("transport `stdio` requires `command`".to_owned());
            }
        }
        Some("http" | "streamable-http") => {
            if raw.url.is_none() {
                return Err("transport `streamable-http` requires `url`".to_owned());
            }
        }
        Some("sse") => {
            return Err("transport `sse` is not supported; use `streamable-http` or `stdio`".to_owned());
        }
        Some(other) => {
            return Err(format!("transport `{other}` is not supported"));
        }
    }
    let sign_in = raw.oauth.and_then(|oauth| RawSignIn::deserialize(oauth).ok());
    Ok(McpServer {
        command: raw.command,
        args: raw.args,
        env: raw.env,
        url: raw.url,
        headers: raw.headers,
        oauth: sign_in.unwrap_or_default().into(),
        disabled: raw.disabled,
    })
}

#[cfg(test)]
mod tests {
    use super::{PROJECT_MCP_FILE, parse_project_file, read_project_file};

    #[test]
    fn parses_supported_entries_skips_sse_and_ignores_unknown_fields() -> Result<(), Box<dyn std::error::Error>> {
        let json = r#"{
            "extraTop": true,
            "mcpServers": {
                "local": {
                    "type": "stdio",
                    "command": "demo",
                    "args": ["--flag"],
                    "env": { "TOKEN": "${API_TOKEN}" },
                    "notes": "ignored"
                },
                "remote": {
                    "type": "streamable-http",
                    "url": "https://example.com/mcp",
                    "headers": { "Authorization": "Bearer ${API_TOKEN}" }
                },
                "legacy": {
                    "type": "sse",
                    "url": "https://example.com/sse"
                },
                "plain_http": {
                    "type": "http",
                    "url": "http://127.0.0.1:8000/mcp"
                }
            }
        }"#;
        let file = parse_project_file(json, PROJECT_MCP_FILE)?;
        assert_eq!(file.servers.len(), 3);
        assert!(file.servers.contains_key("local"));
        assert!(file.servers.contains_key("remote"));
        assert!(file.servers.contains_key("plain_http"));
        assert_eq!(file.skipped.len(), 1);
        assert_eq!(file.skipped[0].name, "legacy");
        assert!(file.skipped[0].reason.contains("sse"));
        Ok(())
    }

    #[test]
    fn missing_project_file_is_empty() -> Result<(), Box<dyn std::error::Error>> {
        let missing = std::env::temp_dir().join(format!("ez-missing-mcp-{}", std::process::id()));
        let file = read_project_file(&missing)?;
        assert!(file.servers.is_empty());
        assert!(file.skipped.is_empty());
        Ok(())
    }

    #[test]
    fn a_folder_with_its_name_does_not_hide_the_file_further_up() -> Result<(), Box<dyn std::error::Error>> {
        let top = std::env::temp_dir().join(format!("ez-folder-mcp-{}", std::process::id()));
        let inner = top.join("inner");
        std::fs::create_dir_all(top.join(".git/refs"))?;
        std::fs::create_dir_all(inner.join(PROJECT_MCP_FILE))?;
        std::fs::write(
            top.join(PROJECT_MCP_FILE),
            r#"{"mcpServers": {"local": {"command": "demo"}}}"#,
        )?;
        let file = read_project_file(&inner);
        std::fs::remove_dir_all(&top)?;
        assert!(file?.servers.contains_key("local"));
        Ok(())
    }

    #[test]
    fn what_a_project_says_about_signing_in_is_read_and_a_secret_is_not() -> Result<(), Box<dyn std::error::Error>> {
        let json = r#"{ "mcpServers": {
            "a": { "url": "https://a.example/mcp",
                   "oauth": { "clientId": "ours", "callbackPort": 8080, "scopes": "read write", "client_secret": "s" } },
            "b": { "url": "https://b.example/mcp", "oauth": false }
        } }"#;
        let loaded = parse_project_file(json, "test.mcp.json")?;
        let sign_in = &loaded.servers["a"].oauth;
        assert_eq!(sign_in.client_id.as_deref(), Some("ours"));
        assert_eq!(sign_in.callback_port, Some(8080));
        assert_eq!(sign_in.scopes, ["read", "write"]);
        assert_eq!(sign_in.client_secret, None);
        assert!(loaded.servers["b"].oauth.is_empty() && loaded.skipped.is_empty());
        Ok(())
    }
}
