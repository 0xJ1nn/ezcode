//! Reading a project's `.mcp.json` file and expanding `${VAR}` references.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ez_protocol::{Environment, McpServer};
use serde::Deserialize;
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

/// Errors raised when expanding environment variable references in a server definition.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExpandError {
    /// A referenced variable is missing and has no default value.
    #[error("environment variable `{name}` is not set and has no default")]
    MissingVariable {
        /// Name of the missing variable.
        name: String,
    },
    /// A `${` marker had no closing `}`.
    #[error("unclosed variable reference starting with `${{`")]
    UnclosedReference,
    /// A `${}` marker did not name a variable.
    #[error("empty variable name in `${{}}`")]
    EmptyVariableName,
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
    #[serde(default)]
    disabled: bool,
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
    Ok(McpServer {
        command: raw.command,
        args: raw.args,
        env: raw.env,
        url: raw.url,
        headers: raw.headers,
        disabled: raw.disabled,
    })
}

/// Expands `${VAR}` and `${VAR:-default}` references in `text` using `env`.
pub fn expand_text(text: &str, env: &Environment) -> Result<String, ExpandError> {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            return Err(ExpandError::UnclosedReference);
        };
        let expression = &after[..end];
        let (name, default) = match expression.split_once(":-") {
            Some((name, fallback)) => (name, Some(fallback)),
            None => (expression, None),
        };
        if name.is_empty() {
            return Err(ExpandError::EmptyVariableName);
        }
        match env.get(name) {
            Some(value) if !value.is_empty() => output.push_str(value),
            Some("") => {
                if let Some(fallback) = default {
                    output.push_str(fallback);
                }
            }
            Some(_) => {}
            None => match default {
                Some(fallback) => output.push_str(fallback),
                None => return Err(ExpandError::MissingVariable { name: name.to_owned() }),
            },
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

/// Expands all `${VAR}` and `${VAR:-default}` references in a server definition.
pub fn expand_server(server: &McpServer, env: &Environment) -> Result<McpServer, ExpandError> {
    let command = server
        .command
        .as_deref()
        .map(|value| expand_text(value, env))
        .transpose()?;
    let url = server.url.as_deref().map(|value| expand_text(value, env)).transpose()?;
    let mut args = Vec::with_capacity(server.args.len());
    for arg in &server.args {
        args.push(expand_text(arg, env)?);
    }
    let mut expanded_env = BTreeMap::new();
    for (name, value) in &server.env {
        expanded_env.insert(name.clone(), expand_text(value, env)?);
    }
    let mut headers = BTreeMap::new();
    for (name, value) in &server.headers {
        headers.insert(name.clone(), expand_text(value, env)?);
    }
    Ok(McpServer {
        command,
        args,
        env: expanded_env,
        url,
        headers,
        disabled: server.disabled,
    })
}

#[cfg(test)]
mod tests {
    use ez_protocol::Environment;

    use super::{ExpandError, PROJECT_MCP_FILE, expand_server, expand_text, parse_project_file, read_project_file};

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
    fn expands_variables_and_defaults_without_leaking_values() -> Result<(), Box<dyn std::error::Error>> {
        let env = Environment::from(vec![
            ("HOST".to_owned(), "localhost".to_owned()),
            ("EMPTY".to_owned(), String::new()),
            ("SECRET_VALUE".to_owned(), "super-secret".to_owned()),
        ]);
        assert_eq!(
            expand_text("http://${HOST}:${PORT:-8080}", &env)?,
            "http://localhost:8080"
        );
        assert_eq!(expand_text("${EMPTY:-fallback}", &env)?, "fallback");
        assert_eq!(expand_text("${EMPTY}", &env)?, "");
        let err = expand_text("Bearer ${MISSING_KEY}", &env);
        assert_eq!(
            err,
            Err(ExpandError::MissingVariable {
                name: "MISSING_KEY".to_owned()
            })
        );
        let text = err.err().map(|error| error.to_string()).unwrap_or_default();
        assert!(text.contains("MISSING_KEY"));
        assert!(!text.contains("super-secret"));
        Ok(())
    }

    #[test]
    fn expands_all_server_fields() -> Result<(), Box<dyn std::error::Error>> {
        let env = Environment::from(vec![
            ("BIN".to_owned(), "/usr/bin/tool".to_owned()),
            ("ARG".to_owned(), "yes".to_owned()),
            ("TOKEN".to_owned(), "abc".to_owned()),
        ]);
        let server = ez_protocol::McpServer {
            command: Some("${BIN}".to_owned()),
            args: vec!["--mode=${ARG}".to_owned()],
            env: std::collections::BTreeMap::from([("AUTH".to_owned(), "${TOKEN}".to_owned())]),
            url: Some("https://${HOST:-example.com}/mcp".to_owned()),
            headers: std::collections::BTreeMap::from([("Authorization".to_owned(), "Bearer ${TOKEN}".to_owned())]),
            disabled: false,
        };
        let expanded = expand_server(&server, &env)?;
        assert_eq!(expanded.command.as_deref(), Some("/usr/bin/tool"));
        assert_eq!(expanded.args, vec!["--mode=yes"]);
        assert_eq!(expanded.env.get("AUTH").map(String::as_str), Some("abc"));
        assert_eq!(expanded.url.as_deref(), Some("https://example.com/mcp"));
        assert_eq!(
            expanded.headers.get("Authorization").map(String::as_str),
            Some("Bearer abc")
        );
        Ok(())
    }
}
