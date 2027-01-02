//! The MCP servers an editor gives a session.

use std::collections::BTreeMap;

use ez_protocol::McpServer;
use serde_json::Value;

use super::rpc::{Refusal, text};

/// Reads the list of a request. A request without one has none.
pub(super) fn read_servers(params: &Value) -> Result<BTreeMap<String, McpServer>, Refusal> {
    let Some(list) = params.get("mcpServers") else {
        return Ok(BTreeMap::new());
    };
    let list = list
        .as_array()
        .ok_or_else(|| Refusal::invalid("`mcpServers` must be a list"))?;
    list.iter().map(read_server).collect()
}

fn read_server(server: &Value) -> Result<(String, McpServer), Refusal> {
    let name = text(server, "name")?.to_owned();
    let read = match server.get("type").and_then(Value::as_str) {
        None | Some("stdio") => McpServer {
            command: Some(as_written(text(server, "command")?)),
            args: words(server)?,
            env: pairs(server, "env")?,
            ..McpServer::default()
        },
        Some("http") => McpServer {
            url: Some(as_written(text(server, "url")?)),
            headers: pairs(server, "headers")?,
            ..McpServer::default()
        },
        Some(kind) => {
            let why = format!("the MCP server `{name}` uses `{kind}`, which ez does not speak; use stdio or http");
            return Err(Refusal::invalid(why));
        }
    };
    Ok((name, read))
}

fn words(server: &Value) -> Result<Vec<String>, Refusal> {
    let list = server.get("args").and_then(Value::as_array).into_iter().flatten();
    let word = |word: &Value| word.as_str().map(as_written);
    let words: Option<Vec<String>> = list.map(word).collect();
    words.ok_or_else(|| Refusal::invalid("the `args` of an MCP server must be text"))
}

/// Variables or headers, which come as a list of names and values.
fn pairs(server: &Value, name: &str) -> Result<BTreeMap<String, String>, Refusal> {
    let list = server.get(name).and_then(Value::as_array).into_iter().flatten();
    list.map(|pair| Ok((text(pair, "name")?.to_owned(), as_written(text(pair, "value")?))))
        .collect()
}

/// The config of ez puts variables in for `${NAME}`. An editor means what it writes, so the mark is written as the
/// default of a variable nobody sets.
fn as_written(text: &str) -> String {
    text.replace("${", "${EZ_AS_WRITTEN:-$}{")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::read_servers;

    #[test]
    fn programs_and_addresses_are_read() {
        let program = json!({
            "name": "files", "command": "/bin/files", "args": ["--stdio"],
            "env": [{ "name": "ROOT", "value": "${HOME}/x" }]
        });
        let address = json!({
            "type": "http", "name": "docs", "url": "https://docs.example/mcp",
            "headers": [{ "name": "X-Team", "value": "shop" }]
        });
        let read = read_servers(&json!({ "mcpServers": [program, address] })).unwrap_or_default();
        let files = read.get("files").cloned().unwrap_or_default();
        assert_eq!(
            (files.command.as_deref(), files.args),
            (Some("/bin/files"), vec!["--stdio".to_owned()])
        );
        assert_eq!(
            files.env.get("ROOT").map(String::as_str),
            Some("${EZ_AS_WRITTEN:-$}{HOME}/x")
        );
        let docs = read.get("docs").cloned().unwrap_or_default();
        assert_eq!(docs.url.as_deref(), Some("https://docs.example/mcp"));
        assert_eq!(docs.headers.get("X-Team").map(String::as_str), Some("shop"));
        assert!(read_servers(&json!({})).is_ok_and(|none| none.is_empty()));
    }

    #[test]
    fn what_cannot_be_used_is_refused() {
        for list in [
            json!("files"),
            json!([{ "command": "x" }]),
            json!([{ "name": "x" }]),
            json!([{ "name": "x", "command": "x", "args": [1] }]),
            json!([{ "name": "x", "type": "sse", "url": "https://x.example" }]),
        ] {
            assert!(read_servers(&json!({ "mcpServers": list })).is_err(), "{list}");
        }
    }
}
