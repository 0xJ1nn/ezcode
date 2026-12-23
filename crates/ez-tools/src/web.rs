//! The web tool: fetch a page as Markdown or query a search endpoint.

use crate::html_md::html_to_markdown;
use crate::project;
use crate::shell_output;
use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use reqwest::redirect::{Action, Attempt, Policy};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

/// Largest response body read from a web fetch, in bytes.
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Default request timeout for network calls.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Default maximum search results returned.
const DEFAULT_RESULTS: usize = 5;
/// Hard cap on requested search results.
const MAX_RESULTS: usize = 20;
/// How many redirects one request follows.
const MAX_REDIRECTS: usize = 5;
/// Default HTML search endpoint accepting `?q=<query>`.
const DEFAULT_SEARCH_URL: &str = "https://duckduckgo.com/html/";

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
    /// Runs a web search query and returns titles, links, and snippets.
    Search {
        /// Words to search for.
        query: String,
        /// Maximum results to return (1..=20, default 5).
        limit: Option<usize>,
    },
}

/// Fetches web pages as Markdown and searches the web.
#[derive(Debug, Clone)]
pub struct WebTool {
    client: Option<reqwest::Client>,
    search_url: String,
}

impl Default for WebTool {
    fn default() -> Self {
        Self::new()
    }
}

impl WebTool {
    /// Creates a `WebTool` configured with the default timeout and search endpoint.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(REQUEST_TIMEOUT)
            .redirect(Policy::custom(same_host))
            .user_agent("ezcode/0.1")
            .build()
            .ok();
        Self {
            client,
            search_url: DEFAULT_SEARCH_URL.to_owned(),
        }
    }

    /// Creates a `WebTool` pointing search queries at a custom endpoint (for tests or proxies).
    pub fn with_search_url(search_url: impl Into<String>) -> Self {
        let mut tool = Self::new();
        tool.search_url = search_url.into();
        tool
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
        schemars::schema_for!(WebInput).to_value()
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

    fn get(&self, url: &str) -> Result<reqwest::RequestBuilder, String> {
        let client = self.client.as_ref().ok_or(NO_CLIENT)?;
        Ok(client.get(url))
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
        let response = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err("the call was cancelled".to_owned()),
            res = self.get(url)?.send() => res.map_err(|error| format!("cannot fetch {url}: {error}"))?,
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
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|ct| ct.contains("html"));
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
        let separator = if self.search_url.contains('?') { '&' } else { '?' };
        let url = format!("{}{separator}q={}", self.search_url, encode_query(query));
        let response = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err("the call was cancelled".to_owned()),
            res = self.get(&url)?.send() => {
                res.map_err(|error| format!("search request failed: {error}"))?
            }
        };
        let status = response.status();
        if !status.is_success() {
            return Err(format!("search returned HTTP {}", status.as_u16()));
        }
        let (bytes, _truncated) = read_capped(response, ctx).await?;
        let body = String::from_utf8_lossy(&bytes);
        if let Ok(json) = serde_json::from_str::<Value>(&body) {
            return format_json_results(&json, count);
        }
        Ok(parse_html_links(&body, count))
    }
}

/// Follows a redirect inside the site that was asked for. The user said yes to that one only.
fn same_host(attempt: Attempt<'_>) -> Action {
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

async fn read_capped(mut response: reqwest::Response, ctx: &Context) -> Result<(Vec<u8>, bool), String> {
    let mut out = Vec::new();
    let mut truncated = false;
    loop {
        let next = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err("the call was cancelled".to_owned()),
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

fn format_json_results(value: &Value, limit: usize) -> Result<String, String> {
    let items = value
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| "search JSON response missing `results` array".to_owned())?;
    let mut lines = Vec::new();
    for item in items.iter().take(limit) {
        let title = item.get("title").and_then(Value::as_str).unwrap_or("(untitled)");
        let url = item.get("url").and_then(Value::as_str).unwrap_or("");
        let snippet = item.get("snippet").and_then(Value::as_str).unwrap_or("");
        if snippet.is_empty() {
            lines.push(format!("- [{title}]({url})"));
        } else {
            lines.push(format!("- [{title}]({url})\n  {snippet}"));
        }
    }
    if lines.is_empty() {
        return Ok("no results".to_owned());
    }
    Ok(lines.join("\n"))
}

fn parse_html_links(html: &str, limit: usize) -> String {
    let mut lines = Vec::new();
    let mut rest = html;
    while lines.len() < limit {
        let Some(a_start) = rest.find("<a ") else {
            break;
        };
        let after_a = &rest[a_start + 3..];
        let Some(tag_close) = after_a.find('>') else {
            break;
        };
        let attrs = &after_a[..tag_close];
        let body = &after_a[tag_close + 1..];
        let Some(end_a) = body.find("</a>") else {
            break;
        };
        if attrs.contains("result__a")
            && let Some(href) = extract_href(attrs)
        {
            let title = html_to_markdown(&body[..end_a]);
            lines.push(format!("- [{title}]({href})"));
        }
        rest = &body[end_a + 4..];
    }
    if lines.is_empty() {
        return "no results".to_owned();
    }
    lines.join("\n")
}

fn extract_href(attrs: &str) -> Option<&str> {
    for quote in ['"', '\''] {
        let needle = format!("href={quote}");
        if let Some(start) = attrs.find(&needle).map(|pos| pos + needle.len())
            && let Some(end) = attrs[start..].find(quote).map(|pos| start + pos)
        {
            return Some(&attrs[start..end]);
        }
    }
    None
}

fn encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
