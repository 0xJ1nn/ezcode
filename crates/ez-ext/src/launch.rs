//! Starting a stdio or streamable HTTP MCP transport and validating its settings.

use std::collections::{BTreeMap, HashMap};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::process::Stdio;

use rmcp::model::Tool as RmcpTool;
use rmcp::serve_client;
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::child_process::TokioChildProcess;
use rmcp::transport::child_process::process_wrap::tokio::CommandWrap;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::{AuthClient, StreamableHttpClientTransport};
use thiserror::Error;
use tokio::time::timeout;

use crate::connection::ConnectionSpec;
use crate::expand::expand_server;
use crate::handler::McpHandler;
use crate::sign_in::{has_own_key, signed_in};
use crate::tool::format_duration;

/// Maximum incoming JSON-RPC line or HTTP response accepted from a server.
/// Set above `rmcp`'s 16 MiB default so oversized answers reach `ez_core::run_guest` and spill to disk.
const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;

/// Errors raised when validating or starting an MCP connection.
#[derive(Debug, Error)]
pub enum ConnectError {
    /// A server definition is missing a transport or defines more than one.
    #[error("{0}")]
    Config(String),
    /// Expanding `${VAR}` references in the server definition failed.
    #[error("{0}")]
    Expand(#[from] crate::expand::ExpandError),
    /// Plain HTTP with custom headers was pointed at a non-loopback host.
    #[error("refusing plain HTTP URL with headers for non-loopback host `{host}`")]
    InsecureHttp {
        /// Host name or address rejected.
        host: String,
    },
    /// A configured HTTP header name or value was invalid.
    #[error("invalid HTTP header `{name}`")]
    InvalidHeader {
        /// Header name only; the value is never included.
        name: String,
    },
    /// Opening the stderr log file or starting the child process failed.
    #[error("failed to start server: {0}")]
    Io(#[from] std::io::Error),
    /// The MCP handshake did not complete.
    #[error("handshake failed: {0}")]
    Handshake(String),
    /// The server wants the user to sign in, or to do it again.
    #[error("needs you to sign in")]
    NeedsSignIn,
    /// The server does not take the key the user set for it.
    #[error("refused the Authorization header in its settings")]
    KeyRefused,
    /// Listing tools failed after the handshake.
    #[error("failed to list tools: {0}")]
    ListTools(String),
    /// Starting the server exceeded `guests.start`.
    #[error("did not finish starting within {0}")]
    StartTimeout(String),
}

impl ConnectError {
    pub(crate) fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Io(_) | Self::Handshake(_) | Self::ListTools(_) | Self::StartTimeout(_)
        )
    }
}

type Started = (RunningService<RoleClient, McpHandler>, Vec<RmcpTool>);

pub(crate) async fn start_and_list(spec: &ConnectionSpec, handler: McpHandler) -> Result<Started, ConnectError> {
    let work = start(spec, handler);
    match spec.limits.start {
        Some(duration) => timeout(duration, work)
            .await
            .map_err(|_| ConnectError::StartTimeout(format_duration(duration)))?,
        None => work.await,
    }
}

async fn start(spec: &ConnectionSpec, handler: McpHandler) -> Result<Started, ConnectError> {
    let expanded = expand_server(&spec.config, &spec.env)?;
    match (&expanded.command, &expanded.url) {
        (Some(_), Some(_)) => Err(ConnectError::Config(
            "server defines both `command` and `url`".to_owned(),
        )),
        (None, None) => Err(ConnectError::Config(
            "server defines neither `command` nor `url`".to_owned(),
        )),
        (Some(program), None) => {
            let log_file = open_log_file(&spec.log_path)?;
            let command = CommandWrap::with_new(program, |cmd| {
                cmd.args(&expanded.args)
                    .current_dir(&spec.folder)
                    .env_clear()
                    .envs(spec.env.for_command())
                    .envs(&expanded.env)
                    .kill_on_drop(true);
            });
            // The library puts it in a group of its own and ends the whole group with it.
            let (transport, _) = TokioChildProcess::builder(command)
                .stderr(Stdio::from(log_file))
                .max_line_length(MAX_MESSAGE_BYTES)
                .spawn()?;
            connect(handler, transport).await
        }
        (None, Some(url)) => {
            let http_config = build_http_config(url, &expanded.headers)?;
            if has_own_key(&expanded.headers) {
                let started = connect(handler, StreamableHttpClientTransport::from_config(http_config)).await;
                return started.map_err(|error| match error {
                    ConnectError::NeedsSignIn => ConnectError::KeyRefused,
                    other => other,
                });
            }
            let key = signed_in(&spec.sign_ins, url).await;
            match key.map_err(|error| ConnectError::Handshake(error.to_string()))? {
                Some(manager) => {
                    validate_http_url(url, true)?;
                    let client = AuthClient::new(http_client()?, manager);
                    connect(handler, StreamableHttpClientTransport::with_client(client, http_config)).await
                }
                None => connect(handler, StreamableHttpClientTransport::from_config(http_config)).await,
            }
        }
    }
}

/// Like the library's own, which it does not give out: a redirect counts only when it stays with the server and
/// keeps the message.
fn http_client() -> Result<reqwest::Client, ConnectError> {
    let stays = reqwest::redirect::Policy::custom(|attempt| {
        let same = attempt.previous().first().map(reqwest::Url::origin) == Some(attempt.url().origin());
        if same && matches!(attempt.status().as_u16(), 307 | 308) {
            reqwest::redirect::Policy::default().redirect(attempt)
        } else {
            attempt.stop()
        }
    });
    let client = reqwest::Client::builder().pool_max_idle_per_host(0).redirect(stays);
    client
        .build()
        .map_err(|error| ConnectError::Handshake(error.to_string()))
}

async fn connect<T, E, A>(handler: McpHandler, transport: T) -> Result<Started, ConnectError>
where
    T: rmcp::transport::IntoTransport<RoleClient, E, A>,
    E: std::error::Error + Send + Sync + 'static,
{
    let running = serve_client(handler, transport).await.map_err(|error| {
        if error.is_authorization_required() {
            ConnectError::NeedsSignIn
        } else {
            ConnectError::Handshake(error.to_string())
        }
    })?;
    let tools = running.peer().list_all_tools().await.map_err(|error| {
        if error.is_authorization_required() {
            ConnectError::NeedsSignIn
        } else {
            ConnectError::ListTools(error.to_string())
        }
    })?;
    Ok((running, tools))
}

fn open_log_file(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn build_http_config(
    url: &str,
    headers: &BTreeMap<String, String>,
) -> Result<StreamableHttpClientTransportConfig, ConnectError> {
    validate_http_url(url, !headers.is_empty())?;
    let mut custom_headers = HashMap::with_capacity(headers.len());
    for (name, value) in headers {
        let key = name
            .parse()
            .map_err(|_| ConnectError::InvalidHeader { name: name.clone() })?;
        let val = value
            .parse()
            .map_err(|_| ConnectError::InvalidHeader { name: name.clone() })?;
        custom_headers.insert(key, val);
    }
    Ok(StreamableHttpClientTransportConfig::with_uri(url.to_owned())
        .custom_headers(custom_headers)
        .max_json_response_size(MAX_MESSAGE_BYTES)
        .max_sse_event_size(MAX_MESSAGE_BYTES))
}

pub(crate) fn validate_http_url(url: &str, has_headers: bool) -> Result<(), ConnectError> {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(ConnectError::Config(format!("invalid server URL `{url}`")));
    };
    if scheme.eq_ignore_ascii_case("https") {
        return Ok(());
    }
    if !scheme.eq_ignore_ascii_case("http") {
        return Err(ConnectError::Config(format!(
            "unsupported URL scheme `{scheme}` for MCP server"
        )));
    }
    if !has_headers {
        return Ok(());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('\\') {
        return Err(ConnectError::InsecureHttp {
            host: authority.to_owned(),
        });
    }
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, right)| right);
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    if is_loopback_host(host) {
        Ok(())
    } else {
        Err(ConnectError::InsecureHttp { host: host.to_owned() })
    }
}

fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return address.is_loopback();
    }
    if let Ok(address) = host.parse::<Ipv6Addr>() {
        return address.is_loopback();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::validate_http_url;

    #[test]
    fn allows_plain_http_with_headers_only_for_loopback() {
        assert!(validate_http_url("https://example.com/mcp", true).is_ok());
        assert!(validate_http_url("http://example.com/mcp", false).is_ok());
        assert!(validate_http_url("http://localhost:3000/mcp", true).is_ok());
        assert!(validate_http_url("http://127.0.0.1:8080/mcp", true).is_ok());
        assert!(validate_http_url("http://[::1]:8080/mcp", true).is_ok());
        assert!(validate_http_url("http://example.com/mcp", true).is_err());
        assert!(validate_http_url("http://localhost@example.com/mcp", true).is_err());
        assert!(validate_http_url("ftp://example.com/mcp", false).is_err());
    }
}
