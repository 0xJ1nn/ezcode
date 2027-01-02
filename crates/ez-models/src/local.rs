//! The models that Ollama and LM Studio have installed, as their servers list them.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ez_protocol::{ApiFormat, ModelEntry, ModelList, Thinks};
use reqwest::{Client, RequestBuilder, Url};
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::catalog::Catalog;
use crate::catalog_refresh::save;
use crate::http::client;
use crate::providers::builtin_providers;

const OLLAMA: &str = "ollama";
const LM_STUDIO: &str = "lmstudio";

/// How long a server has for one answer.
const WAIT: Duration = Duration::from_secs(2);

/// The largest answer ez reads from a server.
const MAX_ANSWER: usize = 8 * 1024 * 1024;

/// Where a server the user runs answers, unless the config says otherwise. `None` for every other provider.
pub fn local_address(provider: &str) -> Option<&'static str> {
    match provider {
        OLLAMA => Some("http://localhost:11434/v1"),
        LM_STUDIO => Some("http://localhost:1234/v1"),
        _ => None,
    }
}

/// Asks both local servers and the configured servers for their models. Each configured entry is
/// `(provider, address, optional key)`. A server that does not answer has none.
pub async fn installed_models(configured: &[(&str, &str, Option<&str>)]) -> Vec<ModelEntry> {
    let configured: Vec<_> = configured
        .iter()
        .map(|(provider, address, key)| (*provider, *address, default_format(provider), *key))
        .collect();
    installed_models_with(&configured).await
}

/// Like [`installed_models`], with the wire format each configured server speaks.
pub async fn installed_models_with(configured: &[(&str, &str, ApiFormat, Option<&str>)]) -> Vec<ModelEntry> {
    let Ok(client) = client() else {
        return Vec::new();
    };
    let root = |provider: &str| {
        let own = configured
            .iter()
            .find(|(name, _, _, _)| *name == provider)
            .map(|(_, address, _, _)| *address);
        let address = own.or_else(|| local_address(provider)).unwrap_or_default();
        address.trim_end_matches('/').trim_end_matches("/v1").to_owned()
    };
    let mut asked = JoinSet::new();
    for (provider, address, format, key) in configured {
        if local_address(provider).is_some() {
            continue;
        }
        let client = client.clone();
        let provider = (*provider).to_owned();
        let address = (*address).to_owned();
        let format = *format;
        let key = key.map(str::to_owned);
        asked.spawn(async move { server_models(client, &provider, &address, format, key.as_deref()).await });
    }
    let studio = tokio::spawn(lm_studio(client.clone(), root(LM_STUDIO)));
    let mut all = ollama(client, root(OLLAMA)).await;
    all.extend(studio.await.unwrap_or_default());
    while let Some(list) = asked.join_next().await {
        all.extend(list.unwrap_or_default());
    }
    all
}

fn default_format(provider: &str) -> ApiFormat {
    match provider {
        "openai" => ApiFormat::Chat,
        "openai-responses" => ApiFormat::Responses,
        _ => builtin_providers()
            .find(|entry| entry.id == provider)
            .map_or(ApiFormat::Chat, |entry| entry.format),
    }
}

/// Whether a server refuses to list its models without a key.
pub async fn wants_key(address: &str) -> bool {
    wants_key_for("", ApiFormat::Chat, address).await
}

/// Whether a server in this API format refuses to list its models without a key.
pub async fn wants_key_for(provider: &str, format: ApiFormat, address: &str) -> bool {
    let Ok(client) = client() else {
        return false;
    };
    let Some(request) = models_request(&client, provider, format, address, None) else {
        return false;
    };
    let asked = request.timeout(WAIT).send().await;
    asked.is_ok_and(|reply| matches!(reply.status().as_u16(), 401 | 403))
}

fn models_request(
    client: &Client,
    provider: &str,
    format: ApiFormat,
    address: &str,
    key: Option<&str>,
) -> Option<RequestBuilder> {
    let key = key.filter(|key| !key.trim().is_empty());
    let base = address.trim_end_matches('/');
    let request = match format {
        ApiFormat::Chat | ApiFormat::Responses | ApiFormat::Mistral => {
            let mut request = client.get(format!("{base}/models"));
            if let Some(key) = key {
                request = request.bearer_auth(key);
            }
            request
        }
        ApiFormat::Anthropic => {
            let root = base.strip_suffix("/v1").unwrap_or(base);
            let mut request = client
                .get(format!("{root}/v1/models"))
                .header("anthropic-version", "2023-06-01");
            if let Some(key) = key {
                request = request.header("x-api-key", key);
            }
            request
        }
        ApiFormat::Gemini => {
            let root = base.strip_suffix("/v1beta").unwrap_or(base);
            let mut request = client.get(format!("{root}/v1beta/models"));
            if let Some(key) = key {
                request = request.header("x-goog-api-key", key);
            }
            request
        }
        ApiFormat::Bedrock => return None,
    };
    Some(crate::identity::apply(request, provider, address, ""))
}

impl Catalog {
    /// Replaces the local servers' models and adds missing configured ones, also in the copy next to `cache_path`.
    /// Returns whether that changed anything.
    pub fn set_local(&mut self, installed: Vec<ModelEntry>, cache_path: Option<&Path>) -> bool {
        let mut fresh = ModelList::default();
        fresh.merge(installed);
        let local = |provider: &str| local_address(provider).is_some();
        let configured: BTreeSet<String> = self
            .configured
            .iter()
            .cloned()
            .chain(
                fresh
                    .entries
                    .iter()
                    .filter(|(_, entry)| !local(&entry.provider))
                    .map(|(key, _)| key.clone()),
            )
            .collect();
        let mut listed = self.list.entries.iter().filter(|(_, entry)| local(&entry.provider));
        let is_known = listed.all(|(key, entry)| fresh.entries.get(key) == Some(entry))
            && fresh.entries.iter().all(|(key, entry)| {
                let known = self.list.entries.get(key);
                known == Some(entry) || (known.is_some() && !local(&entry.provider))
            });
        // Every window asks as it opens. There are thousands of entries, so they are only copied for a change.
        if is_known && configured == *self.configured {
            return false;
        }
        let mut next = (*self.list.entries).clone();
        next.retain(|_, entry| !local(&entry.provider));
        for (key, entry) in fresh.entries.iter() {
            if local(&entry.provider) || !next.contains_key(key) {
                next.insert(key.clone(), entry.clone());
            }
        }
        if let Some(path) = cache_path {
            let entries: Vec<_> = next
                .iter()
                .filter(|(key, entry)| local(&entry.provider) || configured.contains(*key))
                .map(|(_, entry)| entry.clone())
                .collect();
            save(&local_copy(path), &entries);
        }
        self.list.entries = Arc::new(next);
        self.configured = Arc::new(configured);
        true
    }

    /// The models of Ollama, LM Studio and configured servers.
    pub fn local_models(&self) -> impl Iterator<Item = &ModelEntry> {
        self.list
            .entries
            .iter()
            .filter(|(key, entry)| local_address(&entry.provider).is_some() || self.configured.contains(*key))
            .map(|(_, entry)| entry)
    }

    /// Reads the local models as they were last listed.
    pub(crate) fn load_local(&mut self, cache_path: &Path) {
        let text = std::fs::read_to_string(local_copy(cache_path)).unwrap_or_default();
        self.set_local(serde_json::from_str(&text).unwrap_or_default(), None);
    }
}

pub(crate) fn local_copy(cache_path: &Path) -> std::path::PathBuf {
    cache_path.with_file_name("local.json")
}

/// Whether Ollama runs at `address`, or in its usual place, also when it has no models.
pub async fn ollama_runs(address: Option<&str>) -> bool {
    let address = address.or_else(|| local_address(OLLAMA)).unwrap_or_default();
    let root = address.trim_end_matches('/').trim_end_matches("/v1");
    match client() {
        Ok(client) => answer(client.get(format!("{root}/api/tags"))).await.is_some(),
        Err(_) => false,
    }
}

async fn ollama(client: Client, root: String) -> Vec<ModelEntry> {
    let Some(list) = answer(client.get(format!("{root}/api/tags"))).await else {
        return Vec::new();
    };
    let running = answer(client.get(format!("{root}/api/ps"))).await.unwrap_or_default();
    let mut asked = JoinSet::new();
    for model in models(&list) {
        let Some(id) = text(model, "/model").map(str::to_owned) else {
            continue;
        };
        // Ollama also lists models that run on another computer.
        let local = is_this_computer(&root) && text(model, "/remote_host").is_none_or(str::is_empty);
        let same = |running: &&Value| text(running, "/model") == Some(&id);
        let loaded = models(&running)
            .find(same)
            .and_then(|model| number(model, "/context_length"));
        let details = client
            .post(format!("{root}/api/show"))
            .header("content-type", "application/json")
            .body(json!({ "model": id }).to_string());
        asked.spawn(async move {
            let details = answer(details).await.unwrap_or_default();
            ollama_entry(id, local, loaded, &details)
        });
    }
    asked.join_all().await.into_iter().flatten().collect()
}

/// `None` for a model that does not write text, such as one for embeddings.
fn ollama_entry(id: String, local: bool, loaded: Option<u64>, details: &Value) -> Option<ModelEntry> {
    let can = details.get("capabilities").and_then(Value::as_array);
    let can = |what: &str| can.map(|all| all.iter().any(|one| one == what));
    if can("completion") == Some(false) {
        return None;
    }
    let chosen = || {
        let mut settings = text(details, "/parameters")?.lines();
        settings.find_map(|line| line.trim().strip_prefix("num_ctx")?.trim().parse().ok())
    };
    let most = || {
        let mut facts = details.get("model_info")?.as_object()?.iter();
        facts.find_map(|(name, value)| name.ends_with(".context_length").then(|| value.as_u64())?)
    };
    Some(ModelEntry {
        context_window: loaded.or_else(chosen).or_else(most).unwrap_or(0),
        supports_tools: can("tools").unwrap_or(true),
        reads_images: can("vision"),
        ..entry(OLLAMA, id.clone(), id, local)
    })
}

async fn lm_studio(client: Client, root: String) -> Vec<ModelEntry> {
    let list = answer(client.get(format!("{root}/api/v1/models")))
        .await
        .unwrap_or_default();
    let local = is_this_computer(&root);
    let writes = models(&list).filter(|model| text(model, "/type") == Some("llm"));
    writes.filter_map(|model| lm_studio_entry(model, local)).collect()
}

fn lm_studio_entry(model: &Value, local: bool) -> Option<ModelEntry> {
    let id = text(model, "/key")?;
    let can = |what: &str| model.pointer(what).and_then(Value::as_bool);
    let loaded = number(model, "/loaded_instances/0/config/context_length");
    Some(ModelEntry {
        context_window: loaded.or_else(|| number(model, "/max_context_length")).unwrap_or(0),
        supports_tools: can("/capabilities/trained_for_tool_use").unwrap_or(true),
        reads_images: can("/capabilities/vision"),
        ..entry(
            LM_STUDIO,
            id.to_owned(),
            text(model, "/display_name").unwrap_or(id).to_owned(),
            local,
        )
    })
}

fn entry(provider: &str, id: String, label: String, local: bool) -> ModelEntry {
    ModelEntry {
        provider: provider.to_owned(),
        id,
        label,
        address: None,
        format: None,
        context_window: 0,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: Thinks::default(),
        released: None,
    }
}

async fn server_models(
    client: Client,
    provider: &str,
    address: &str,
    format: ApiFormat,
    key: Option<&str>,
) -> Vec<ModelEntry> {
    let Some(request) = models_request(&client, provider, format, address, key) else {
        return Vec::new();
    };
    let Some(list) = answer(request).await else {
        return Vec::new();
    };
    let items = list
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| list.get("models").and_then(Value::as_array))
        .into_iter()
        .flatten();
    items
        .filter_map(|model| {
            let raw = text(model, "/id").or_else(|| text(model, "/name"))?;
            let id = raw.strip_prefix("models/").unwrap_or(raw);
            let window = number(model, "/context_length")
                .or_else(|| number(model, "/max_model_len"))
                .or_else(|| number(model, "/inputTokenLimit"))
                .unwrap_or(0);
            let label = text(model, "/display_name")
                .or_else(|| text(model, "/displayName"))
                .unwrap_or(id);
            Some(ModelEntry {
                context_window: window,
                max_output: number(model, "/outputTokenLimit"),
                ..entry(provider, id.to_owned(), label.to_owned(), false)
            })
        })
        .collect()
}

async fn answer(request: RequestBuilder) -> Option<Value> {
    let mut reply = request.timeout(WAIT).send().await.ok()?.error_for_status().ok()?;
    if reply.content_length().is_some_and(|len| len > MAX_ANSWER as u64) {
        return None;
    }
    let mut body = Vec::new();
    while let Some(piece) = reply.chunk().await.ok()? {
        if body.len().saturating_add(piece.len()) > MAX_ANSWER {
            return None;
        }
        body.extend_from_slice(&piece);
    }
    serde_json::from_slice(&body).ok()
}

fn models(list: &Value) -> impl Iterator<Item = &Value> {
    list.get("models").and_then(Value::as_array).into_iter().flatten()
}

fn text<'a>(value: &'a Value, at: &str) -> Option<&'a str> {
    value.pointer(at).and_then(Value::as_str)
}

fn number(value: &Value, at: &str) -> Option<u64> {
    value.pointer(at).and_then(Value::as_u64)
}

fn is_this_computer(address: &str) -> bool {
    let url = Url::parse(address).ok();
    let host = url.as_ref().and_then(Url::host_str);
    matches!(host, Some("localhost" | "127.0.0.1" | "[::1]"))
}
