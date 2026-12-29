//! JSON-RPC initialize payload, error types, and replies to server-initiated requests.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use crate::findings::Collected;

/// Settings needed to initialize one server connection.
#[derive(Debug, Clone)]
pub(crate) struct ServerConfig {
    pub(crate) folder: PathBuf,
    pub(crate) options: Option<Value>,
    pub(crate) start_limit: Option<Duration>,
}

/// Why starting or talking to a language server failed.
#[derive(Debug)]
pub(crate) enum ServerError {
    Start(String),
    Handshake(String),
    StartTimeout(Duration),
    Closed(String),
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(reason) => write!(f, "could not start ({reason})"),
            Self::Handshake(reason) => write!(f, "failed to initialize ({reason})"),
            Self::StartTimeout(limit) => write!(f, "did not finish starting within {}s", limit.as_secs()),
            Self::Closed(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for ServerError {}

/// Outcome of waiting for a change to settle on one server.
pub(crate) enum WaitOutcome {
    Settled(Collected),
    TimedOut(Collected),
    Dead(String),
}

/// Builds the LSP `initialize` request without `workspace.didChangeWatchedFiles.dynamicRegistration`.
pub(crate) fn initialize_request(root_uri: &str, folder_name: &str, options: Option<&Value>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            // A server that got ours would look for it, not see it from inside the sandbox, and end.
            "processId": null,
            "rootUri": root_uri,
            "workspaceFolders": [{ "uri": root_uri, "name": folder_name }],
            "initializationOptions": options,
            "capabilities": {
                "textDocument": {
                    "synchronization": { "didSave": true },
                    "publishDiagnostics": { "versionSupport": true },
                    "diagnostic": {}
                },
                "window": { "workDoneProgress": true },
                "workspace": {
                    "configuration": true,
                    "workspaceFolders": true
                },
                "experimental": { "serverStatusNotification": true }
            }
        }
    })
}

/// Builds a `textDocument/didOpen` notification.
pub(crate) fn did_open_note(doc_uri: &str, language_id: &str, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": { "uri": doc_uri, "languageId": language_id, "version": 1, "text": text }
        }
    })
}

/// Builds a full-text `textDocument/didChange` notification.
pub(crate) fn did_change_note(doc_uri: &str, version: i64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": doc_uri, "version": version },
            "contentChanges": [{ "text": text }]
        }
    })
}

/// Builds a `textDocument/diagnostic` pull request.
pub(crate) fn diagnostic_pull_request(id: u64, doc_uri: &str, previous_result_id: Option<String>) -> Value {
    let mut params = json!({ "textDocument": { "uri": doc_uri } });
    if let Some(prev) = previous_result_id
        && let Some(obj) = params.as_object_mut()
    {
        obj.insert("previousResultId".to_owned(), Value::String(prev));
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "textDocument/diagnostic",
        "params": params
    })
}

/// Builds the response to a server-to-client JSON-RPC request.
pub(crate) fn reply_to_request(
    id: Value,
    method: &str,
    params: Option<&Value>,
    root_uri: &str,
    folder_name: &str,
    options: Option<&Value>,
) -> Value {
    match method {
        "workspace/configuration" => {
            let values = params
                .and_then(|p| p.get("items"))
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .map(|item| option_section(options, item.get("section").and_then(Value::as_str)))
                        .collect::<Vec<Value>>()
                })
                .unwrap_or_default();
            json!({ "jsonrpc": "2.0", "id": id, "result": values })
        }
        "workspace/workspaceFolders" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": [{ "uri": root_uri, "name": folder_name }]
        }),
        "client/registerCapability" | "client/unregisterCapability" | "window/workDoneProgress/create" => {
            json!({ "jsonrpc": "2.0", "id": id, "result": null })
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": "method not found" }
        }),
    }
}

fn option_section(options: Option<&Value>, section: Option<&str>) -> Value {
    let (Some(mut current), Some(section)) = (options, section) else {
        return Value::Null;
    };
    if section.is_empty() {
        return current.clone();
    }
    for part in section.split('.') {
        let Some(next) = current.get(part) else {
            return Value::Null;
        };
        current = next;
    }
    current.clone()
}
