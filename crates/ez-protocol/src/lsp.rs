//! Which language servers say what is wrong with the code after a model changed it.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

const DEFAULT_WAIT_SECONDS: u64 = 10;

/// Whether language servers check changed code, and which.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Lsp {
    /// `true` uses the servers `ez` knows and finds on this computer, `false` none.
    Known(bool),
    /// The known ones too, changed or joined by these, by name.
    Named(BTreeMap<String, LanguageServer>),
}

impl Default for Lsp {
    fn default() -> Self {
        Self::Known(false)
    }
}

impl<'de> Deserialize<'de> for Lsp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Read in two steps, so a mistake in a server is named and not "no variant matched".
        match Value::deserialize(deserializer)? {
            Value::Bool(on) => Ok(Self::Known(on)),
            servers @ Value::Object(_) => serde_json::from_value(servers)
                .map(Self::Named)
                .map_err(D::Error::custom),
            _ => Err(D::Error::custom("lsp takes true, false or servers by name")),
        }
    }
}

/// One language server. For one `ez` knows, what is left out stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LanguageServer {
    /// The program that is the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Its arguments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// Variables it gets beside those of the terminal.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The endings of its files with the name of the language, such as `".rs": "rust"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extensions: Option<BTreeMap<String, String>>,
    /// Settings of its own, sent as it starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Value>,
    /// Seconds a change waits for its answer. `null` waits until it is done.
    pub wait: Option<u64>,
    /// Leaves it out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

impl Default for LanguageServer {
    fn default() -> Self {
        Self {
            command: None,
            args: None,
            env: BTreeMap::new(),
            extensions: None,
            options: None,
            wait: Some(DEFAULT_WAIT_SECONDS),
            disabled: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Lsp;

    #[test]
    fn it_is_a_switch_or_servers_by_name() -> Result<(), serde_json::Error> {
        let read = serde_json::from_str::<Lsp>;
        assert_eq!(read("true")?, Lsp::Known(true));
        let Lsp::Named(servers) = read(r#"{ "rust": { "wait": null }, "go": { "disabled": true } }"#)? else {
            return Err(serde::de::Error::custom("servers by name"));
        };
        assert_eq!(servers["rust"].wait, None);
        assert!(servers["go"].disabled && servers["go"].wait == Some(10));
        Ok(())
    }

    #[test]
    fn a_mistake_is_named() {
        let wrong = |text: &str| {
            serde_json::from_str::<Lsp>(text)
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default()
        };
        assert!(wrong(r#"{ "rust": { "comand": "x" } }"#).contains("unknown field `comand`"));
        assert!(wrong("3").contains("true, false or servers by name"));
    }
}
