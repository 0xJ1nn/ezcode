//! The web tool: fetch a page as Markdown, or search the web with the service the user chose.

use crate::html_md::html_to_markdown;
use crate::project;
use crate::shell_output;
use crate::tool::{Context, Tool, text_result};
use crate::web_search::SearchService;
use ez_protocol::{Environment, ToolResult, WebSearch};
use reqwest::header::CONTENT_TYPE;
use reqwest::redirect::{Action, Attempt, Policy};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

/// Largest response body read from a web fetch, in bytes.
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Default request timeout for network calls.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Default maximum search results returned.
const DEFAULT_RESULTS: usize = 5;
/// Hard cap on requested search results.
const MAX_RESULTS: usize = 20;
/// How many redirects one request follows.
const MAX_REDIRECTS: usize = 5;
/// What a call returns when the user stopped the turn.
pub(crate) const CANCELLED: &str = "the call was cancelled";

/// Why no web address can be reached. The HTTP client is made from the certificates of the system.
pub const NO_CLIENT: &str = "cannot make secure connections: this system seems to have no certificates. \
     Install its package ca-certificates";

/// One web action requested by the model.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum WebInput {
    /// Fetches an HTTP or HTTPS URL and converts HTML responses to Markdown.
    Fetch {
        /// Full `http://` or `https://` URL to read.
        url: String,
    },
    /// Runs a web search query and returns titles, addresses, and text from the pages.
    Search {
        /// Words to search for.
        query: String,
        /// Maximum results to return (1..=20, default 5).
        limit: Option<usize>,
    },
}

/// Looks up a name to public addresses only, so a fetched page cannot reach this computer or the local network.
struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let found = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|error| format!("cannot resolve {host}: {error}"))?;
            let public: Vec<SocketAddr> = found.filter(|address| ez_sandbox::is_public_ip(address.ip())).collect();
            if public.is_empty() {
                return Err(format!("{host} resolves only to a local or private address").into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(public.into_iter());
            Ok(addrs)
        })
    }
}

/// True when a host names this computer or a local network, by name or by address.
fn is_local_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(address) = host.parse::<IpAddr>() {
        return !ez_sandbox::is_public_ip(address);
    }
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local")
}

/// Fetches web pages as Markdown and searches the web.
#[derive(Debug, Clone)]
pub struct WebTool {
    client: Option<reqwest::Client>,
    search: SearchService,
    allow_local: bool,
}

impl Default for WebTool {
    fn default() -> Self {
        Self::new(WebSearch::default(), &Environment::default())
    }
}

impl WebTool {
    /// Creates a `WebTool` that fetches public addresses only, and searches with this service. `env` may have
    /// the user's key for it.
    pub fn new(search: WebSearch, env: &Environment) -> Self {
        Self::build(false, SearchService::new(search, env))
    }

    /// Creates a `WebTool` that may also fetch loopback and private addresses, for tests against a local server.
    #[doc(hidden)]
    pub fn for_local_tests() -> Self {
        Self::build(true, SearchService::new(WebSearch::default(), &Environment::default()))
    }

    /// Creates a `WebTool` that reaches a service at another address, for tests against a local server.
    #[doc(hidden)]
    pub fn with_search_at(search: WebSearch, address: impl Into<String>, env: &Environment) -> Self {
        Self::build(true, SearchService::at(search, address.into(), env))
    }

    fn build(allow_local: bool, search: SearchService) -> Self {
        let mut builder = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(REQUEST_TIMEOUT)
            .redirect(Policy::custom(same_host))
            .user_agent("ezcode/0.1");
        if !allow_local {
            builder = builder.dns_resolver(Arc::new(PublicOnly));
        }
        Self {
            client: builder.build().ok(),
            search,
            allow_local,
        }
    }
}

impl Tool for WebTool {
    fn name(&self) -> &'static str {
        "web"
    }

    fn description(&self) -> &'static str {
        "Fetch an HTTP/HTTPS page as Markdown, or search the web for documentation and references."
    }

    fn input_schema(&self) -> Value {
        crate::tool::input_schema::<WebInput>()
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(self.execute(input, ctx).await)
    }
}

impl WebTool {
    async fn execute(&self, input: Value, ctx: &Context) -> Result<String, String> {
        let parsed: WebInput =
            serde_json::from_value(input).map_err(|error| format!("invalid web arguments: {error}"))?;
        project::check_cancelled(ctx)?;
        match parsed {
            WebInput::Fetch { url } => self.fetch(&url, ctx).await,
            WebInput::Search { query, limit } => self.search(&query, limit, ctx).await,
        }
    }

    fn client(&self) -> Result<&reqwest::Client, String> {
        self.client.as_ref().ok_or_else(|| NO_CLIENT.to_owned())
    }

    async fn fetch(&self, url: &str, ctx: &Context) -> Result<String, String> {
        let address = reqwest::Url::parse(url).map_err(|error| format!("{url} is not a web address: {error}"))?;
        if !matches!(address.scheme(), "http" | "https") {
            return Err(format!("web fetch accepts http:// or https:// URLs only: {url}"));
        }
        if !address.username().is_empty() || address.password().is_some() {
            return Err(format!(
                "{url} has a name in front of its host; ask for the address without it"
            ));
        }
        if !self.allow_local && address.host_str().is_some_and(is_local_host) {
            return Err(format!(
                "web fetch reaches public internet addresses only: {url} points at this computer or a local network"
            ));
        }
        let response = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err(CANCELLED.to_owned()),
            res = self.client()?.get(url).send() => res.map_err(|error| format!("cannot fetch {url}: {error}"))?,
        };
        let status = response.status();
        if status.is_redirection() {
            let place = response.headers().get(reqwest::header::LOCATION);
            let place = place.and_then(|value| value.to_str().ok()).unwrap_or("another address");
            return Err(format!(
                "{url} moved to {place}, which is another site; fetch that address to go on"
            ));
        }
        if !status.is_success() {
            return Err(format!("GET {url} returned HTTP {}", status.as_u16()));
        }
        let is_html = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|ct| ct.to_ascii_lowercase().contains("html"));
        let (bytes, truncated) = read_capped(response, ctx).await?;
        let text = String::from_utf8_lossy(&bytes);
        let mut rendered = if is_html {
            html_to_markdown(&text)
        } else {
            text.into_owned()
        };
        if truncated {
            rendered.push_str("\n[response truncated at 2 MB]");
        }
        Ok(shell_output::trim_for_model(rendered).await)
    }

    async fn search(&self, query: &str, limit: Option<usize>, ctx: &Context) -> Result<String, String> {
        if query.trim().is_empty() {
            return Err("web search needs a non-empty query".to_owned());
        }
        let count = limit.unwrap_or(DEFAULT_RESULTS);
        if !(1..=MAX_RESULTS).contains(&count) {
            return Err(format!("limit must be from 1 to {MAX_RESULTS}, not {count}"));
        }
        let found = self.search.search(query, count, ctx).await?;
        Ok(shell_output::trim_for_model(found).await)
    }
}

/// Follows a redirect inside the site that was asked for. The user said yes to that one only.
pub(crate) fn same_host(attempt: Attempt<'_>) -> Action {
    if attempt.previous().len() > MAX_REDIRECTS {
        return attempt.error("too many redirects");
    }
    let stays = attempt.previous().last().is_some_and(|from| {
        let to = attempt.url();
        let safer = from.scheme() == "http" && to.scheme() == "https";
        from.host_str() == to.host_str() && (from.origin() == to.origin() || safer)
    });
    if stays { attempt.follow() } else { attempt.stop() }
}

pub(crate) async fn read_capped(mut response: reqwest::Response, ctx: &Context) -> Result<(Vec<u8>, bool), String> {
    let mut out = Vec::new();
    let mut truncated = false;
    loop {
        let next = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err(CANCELLED.to_owned()),
            chunk = response.chunk() => chunk.map_err(|error| format!("failed reading response body: {error}"))?,
        };
        let Some(bytes) = next else {
            break;
        };
        let room = MAX_BODY_BYTES.saturating_sub(out.len());
        if room == 0 {
            truncated = true;
            break;
        }
        if bytes.len() > room {
            out.extend_from_slice(&bytes[..room]);
            truncated = true;
            break;
        }
        out.extend_from_slice(&bytes);
    }
    Ok((out, truncated))
}
