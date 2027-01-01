//! Filling in `${VAR}` and `${VAR:-default}` in the settings of a server.

use std::collections::BTreeMap;

use ez_protocol::{Environment, McpServer, McpSignIn};
use thiserror::Error;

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
    let filled = |value: &Option<String>| value.as_deref().map(|value| expand_text(value, env)).transpose();
    let oauth = McpSignIn {
        client_id: filled(&server.oauth.client_id)?,
        client_secret: filled(&server.oauth.client_secret)?,
        ..server.oauth.clone()
    };
    Ok(McpServer {
        command,
        args,
        env: expanded_env,
        url,
        headers,
        oauth,
        disabled: server.disabled,
    })
}

#[cfg(test)]
mod tests {
    use ez_protocol::Environment;

    use super::{ExpandError, expand_server, expand_text};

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
            oauth: ez_protocol::McpSignIn {
                client_secret: Some("${TOKEN}".to_owned()),
                ..ez_protocol::McpSignIn::default()
            },
            disabled: false,
        };
        let expanded = expand_server(&server, &env)?;
        assert_eq!(expanded.command.as_deref(), Some("/usr/bin/tool"));
        assert_eq!(expanded.args, vec!["--mode=yes"]);
        assert_eq!(expanded.env.get("AUTH").map(String::as_str), Some("abc"));
        assert_eq!(expanded.oauth.client_secret.as_deref(), Some("abc"));
        assert_eq!(expanded.url.as_deref(), Some("https://example.com/mcp"));
        assert_eq!(
            expanded.headers.get("Authorization").map(String::as_str),
            Some("Bearer abc")
        );
        Ok(())
    }
}
