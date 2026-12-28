//! Asks the search service the user chose, and gives what it found in one form.

use std::fmt::{self, Write as _};
use std::time::Duration;

use ez_protocol::{Environment, WebSearch};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::tool::Context;
use crate::web::{CANCELLED, NO_CLIENT, REQUEST_TIMEOUT, read_capped, same_host};

/// Exa's MCP server, which searches without an account or a key up to a limit per day.
const EXA: &str = "https://mcp.exa.ai/mcp";
/// Parallel's, which does the same.
const PARALLEL: &str = "https://mcp.parallel.ai/mcp";

/// The service that answers searches.
#[derive(Clone)]
pub(crate) struct SearchService {
    service: WebSearch,
    /// Where it is reached.
    address: String,
    /// The user's key for it, which lifts the free limit.
    key: Option<String>,
    client: Option<Client>,
}

impl fmt::Debug for SearchService {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.name())
    }
}

/// One page a service found.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Hit {
    title: Option<String>,
    url: String,
    /// What SearXNG shows of the page.
    content: Option<String>,
    /// What Parallel shows of it.
    excerpts: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Hits {
    results: Vec<Hit>,
}

impl SearchService {
    /// The service as the user chose it, with their key when `env` has one.
    pub(crate) fn new(service: WebSearch, env: &Environment) -> Self {
        let address = match &service {
            WebSearch::Exa => EXA.to_owned(),
            WebSearch::Parallel => PARALLEL.to_owned(),
            WebSearch::Searxng(address) => address.clone(),
        };
        Self::at(service, address, env)
    }

    /// The service, reached at another address.
    pub(crate) fn at(service: WebSearch, address: String, env: &Environment) -> Self {
        // Unlike a page, the address is the user's own choice, so it may be on this computer.
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::custom(same_host))
            .user_agent("ezcode/0.1");
        let key = key_name(&service).and_then(|name| env.get(name));
        Self {
            key: key.filter(|key| !key.is_empty()).map(str::to_owned),
            service,
            address,
            client: client.build().ok(),
        }
    }

    /// What it is called.
    pub(crate) fn name(&self) -> &'static str {
        match self.service {
            WebSearch::Exa => "Exa",
            WebSearch::Parallel => "Parallel",
            WebSearch::Searxng(_) => "SearXNG",
        }
    }

    /// The first `count` pages for `query`.
    pub(crate) async fn search(&self, query: &str, count: usize, ctx: &Context) -> Result<String, String> {
        let name = self.name();
        let request = match self.service {
            WebSearch::Exa => self.call("web_search_exa", json!({ "query": query, "numResults": count }))?,
            WebSearch::Parallel => self.call("web_search", json!({ "objective": query, "search_queries": [query] }))?,
            WebSearch::Searxng(_) => self.ask_searxng(query)?,
        };
        let response = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err(CANCELLED.to_owned()),
            res = request.send() => res.map_err(|error| format!("{name} cannot be asked: {error}"))?,
        };
        let status = response.status();
        match (&self.service, status) {
            (WebSearch::Exa | WebSearch::Parallel, StatusCode::TOO_MANY_REQUESTS) => {
                return Err(self.used_up());
            }
            (WebSearch::Searxng(_), StatusCode::FORBIDDEN) => {
                return Err(format!(
                    "the SearXNG server at {} refused. It needs `json` in the list `formats` under `search` in its \
                     settings.yml",
                    self.address
                ));
            }
            _ if !status.is_success() => return Err(format!("{name} answered with HTTP {}", status.as_u16())),
            _ => {}
        }
        let (bytes, _truncated) = read_capped(response, ctx).await?;
        let body = String::from_utf8_lossy(&bytes);
        let found = match self.service {
            WebSearch::Exa => text_of(&self.answer(&body)?).to_owned(),
            WebSearch::Parallel => {
                let answer = self.answer(&body)?;
                pages(serde_json::from_str(text_of(&answer)), count).ok_or("Parallel sent an answer that is no list")?
            }
            WebSearch::Searxng(_) => {
                pages(serde_json::from_str(&body), count).ok_or("the SearXNG server sent an answer that is no list")?
            }
        };
        Ok(format!("Found with {name}:\n\n{found}"))
    }

    fn client(&self) -> Result<&Client, String> {
        self.client.as_ref().ok_or_else(|| NO_CLIENT.to_owned())
    }

    fn call(&self, tool: &str, arguments: Value) -> Result<reqwest::RequestBuilder, String> {
        let call = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        let mut request = self
            .client()?
            .post(&self.address)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json, text/event-stream")
            .body(call.to_string());
        if let Some(key) = &self.key {
            request = request.header("x-api-key", key);
        }
        Ok(request)
    }

    fn used_up(&self) -> String {
        let name = self.name();
        match key_name(&self.service) {
            Some(variable) if self.key.is_none() => format!(
                "{name} allows no more free searches for now. A key in {variable} lifts that, and `web_search` in \
                 the config chooses another service"
            ),
            _ => format!("{name} allows no more searches for now"),
        }
    }

    /// The answer to a call.
    fn answer(&self, body: &str) -> Result<Value, String> {
        let result = answer(body)?;
        let text = text_of(&result);
        if result["isError"] != true {
            return Ok(result);
        }
        // Exa says so with a page of advice for a model.
        if text.to_ascii_lowercase().contains("rate limit") {
            return Err(self.used_up());
        }
        Err(format!("search failed: {text}"))
    }

    fn ask_searxng(&self, query: &str) -> Result<reqwest::RequestBuilder, String> {
        let address = format!("{}/search", self.address.trim_end_matches('/'));
        let mut address = Url::parse(&address).map_err(|error| {
            format!(
                "`web_search` has {} for SearXNG, which is no web address: {error}",
                self.address
            )
        })?;
        address
            .query_pairs_mut()
            .append_pair("q", query)
            .append_pair("format", "json");
        Ok(self.client()?.get(address))
    }
}

/// The variable that holds the user's key for a service.
fn key_name(service: &WebSearch) -> Option<&'static str> {
    match service {
        WebSearch::Exa => Some("EXA_API_KEY"),
        WebSearch::Parallel => Some("PARALLEL_API_KEY"),
        WebSearch::Searxng(_) => None,
    }
}

/// The pages of a list, in the form Exa has them.
fn pages(hits: Result<Hits, serde_json::Error>, count: usize) -> Option<String> {
    let hits = hits.ok()?.results;
    if hits.is_empty() {
        return Some("no results".to_owned());
    }
    let mut text = String::new();
    for hit in hits.iter().take(count) {
        let title = hit.title.as_deref().unwrap_or(&hit.url);
        let _ = write!(text, "Title: {title}\nURL: {}\n", hit.url);
        for part in hit.content.iter().chain(&hit.excerpts) {
            let _ = writeln!(text, "{}", part.trim());
        }
        text.push('\n');
    }
    Some(text.trim_end().to_owned())
}

/// The answer to a call. It comes as JSON, or as a stream of events with JSON in their data.
fn answer(body: &str) -> Result<Value, String> {
    let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
    let mut answer = normalized
        .split("\n\n")
        .filter_map(event_data)
        .filter_map(|data| serde_json::from_str::<Value>(&data).ok())
        .find(|message| message.get("result").is_some() || message.get("error").is_some())
        .ok_or("the search service sent no answer")?;
    if let Some(error) = answer.get("error") {
        let why = error["message"].as_str().unwrap_or("no reason given");
        return Err(format!("search failed: {why}"));
    }
    Ok(answer["result"].take())
}

fn text_of(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap_or("no results")
}

/// The `data:` lines of one event joined with newlines, or the whole block when it is plain JSON.
fn event_data(event: &str) -> Option<String> {
    let mut data = Vec::new();
    for line in event.lines() {
        if let Some(value) = line.strip_prefix("data:") {
            data.push(value.strip_prefix(' ').unwrap_or(value));
        }
    }
    if !data.is_empty() {
        return Some(data.join("\n"));
    }
    let plain = event.trim();
    (!plain.is_empty()).then(|| plain.to_owned())
}
