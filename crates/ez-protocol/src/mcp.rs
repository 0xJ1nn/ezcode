//! Configuration types for MCP servers and guest process limits.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const DEFAULT_START_SECONDS: u64 = 30;
const DEFAULT_TIME_SECONDS: u64 = 60;
const DEFAULT_TRIES: u32 = 5;
const DEFAULT_SIZE_BYTES: u64 = 262_144;
const DEFAULT_SHARE_PERCENT: u32 = 5;

/// One MCP server configured by the user.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct McpServer {
    /// Program to run for a stdio server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Arguments passed to the program.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Environment variables passed to the program, expanded before launch.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Address of a streamable HTTP server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// HTTP headers sent with every request, expanded before launch.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// How to sign in to a server that does not know ezCODE by itself.
    #[serde(skip_serializing_if = "McpSignIn::is_empty")]
    pub oauth: McpSignIn,
    /// Leaves the server configured without starting it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

/// What a server's owner gave out for signing in. Most servers need none of it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct McpSignIn {
    /// The name the server knows this program by.
    #[serde(skip_serializing_if = "Option::is_none", alias = "clientId")]
    pub client_id: Option<String>,
    /// The secret that belongs to that name, expanded before use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// The port of this computer the browser comes back to; a free one when not set.
    #[serde(skip_serializing_if = "Option::is_none", alias = "callbackPort")]
    pub callback_port: Option<u16>,
    /// What to ask for; what the server names when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
}

impl McpSignIn {
    /// Whether nothing is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Limits applied to guest MCP servers; setting a field to `null` switches that limit off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Guests {
    /// Seconds allowed for a server to start and list its tools.
    pub start: Option<u64>,
    /// Seconds allowed without a response or progress notification before ending a call.
    pub time: Option<u64>,
    /// Reconnect attempts after a lost connection before staying stopped.
    pub tries: Option<u32>,
    /// Bytes of a tool answer kept in memory before spilling the full answer to disk.
    pub size: Option<u64>,
    /// Percent of the model's context window the definitions of their tools may take in a request. Past it the
    /// request has the names, and the model looks the definitions up. `null` always sends them.
    pub share: Option<u32>,
}

impl Default for Guests {
    fn default() -> Self {
        Self {
            start: Some(DEFAULT_START_SECONDS),
            time: Some(DEFAULT_TIME_SECONDS),
            tries: Some(DEFAULT_TRIES),
            size: Some(DEFAULT_SIZE_BYTES),
            share: Some(DEFAULT_SHARE_PERCENT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Guests, McpServer};

    #[test]
    fn guest_defaults_and_null_overrides_parse() {
        let defaults: Guests = serde_json::from_str("{}").unwrap_or(Guests {
            start: None,
            time: None,
            tries: None,
            size: None,
            share: None,
        });
        assert_eq!(defaults.share, Some(5));
        assert_eq!(defaults.start, Some(30));
        assert_eq!(defaults.time, Some(60));
        assert_eq!(defaults.tries, Some(5));
        assert_eq!(defaults.size, Some(262_144));

        let parsed: Result<Guests, _> = serde_json::from_str(r#"{"time": null, "tries": 2}"#);
        assert_eq!(
            parsed.ok(),
            Some(Guests {
                start: Some(30),
                time: None,
                tries: Some(2),
                size: Some(262_144),
                share: Some(5),
            })
        );
    }

    #[test]
    fn mcp_server_skips_empty_fields_and_rejects_unknown_fields() {
        let server = McpServer {
            command: Some("demo".to_owned()),
            ..McpServer::default()
        };
        let encoded = serde_json::to_string(&server).ok();
        assert_eq!(encoded.as_deref(), Some(r#"{"command":"demo"}"#));
        assert!(serde_json::from_str::<McpServer>(r#"{"unknown": true}"#).is_err());
    }
}
