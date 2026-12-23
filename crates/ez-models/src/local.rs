//! The models that Ollama and LM Studio have installed, as their servers list them.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, RequestBuilder, Url};
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::catalog::{Catalog, ModelEntry};
use crate::catalog_refresh::save;
use crate::effort::Thinks;
use crate::http::client;

const OLLAMA: &str = "ollama";
const LM_STUDIO: &str = "lmstudio";

/// How long a server has for one answer.
const WAIT: Duration = Duration::from_secs(2);

/// Where a server the user runs answers, unless the config says otherwise. `None` for every other provider.
pub fn local_address(provider: &str) -> Option<&'static str> {
    match provider {
        OLLAMA => Some("http://localhost:11434/v1"),
        LM_STUDIO => Some("http://localhost:1234/v1"),
        _ => None,
    }
}

/// Asks both servers for their models. `own` is the provider in the config, with its address.
/// A server that does not answer has none.
pub async fn installed_models(own: Option<(&str, &str)>) -> Vec<ModelEntry> {
    let Ok(client) = client() else {
        return Vec::new();
    };
    let root = |provider: &str| {
        let own = own.filter(|(name, _)| *name == provider).map(|(_, address)| address);
        let address = own.or_else(|| local_address(provider)).unwrap_or_default();
        address.trim_end_matches('/').trim_end_matches("/v1").to_owned()
    };
    let studio = tokio::spawn(lm_studio(client.clone(), root(LM_STUDIO)));
    let mut all = ollama(client, root(OLLAMA)).await;
    all.extend(studio.await.unwrap_or_default());
    all
}

impl Catalog {
    /// Puts `installed` in place of the local models known so far, also in the copy next to `cache_path`.
    /// Returns whether that changed anything.
    pub fn set_local(&mut self, installed: Vec<ModelEntry>, cache_path: Option<&Path>) -> bool {
        let mut fresh = Self::default();
        fresh.merge(installed);
        if self.local_models().eq(fresh.entries.values()) {
            return false;
        }
        if let Some(path) = cache_path {
            let entries: Vec<_> = fresh.entries.values().cloned().collect();
            save(&local_copy(path), &entries);
        }
        let entries = Arc::make_mut(&mut self.entries);
        entries.retain(|_, entry| local_address(&entry.provider).is_none());
        entries.extend(Arc::unwrap_or_clone(fresh.entries));
        true
    }

    /// The models of Ollama and LM Studio.
    pub fn local_models(&self) -> impl Iterator<Item = &ModelEntry> {
        let local = |entry: &&ModelEntry| local_address(&entry.provider).is_some();
        self.entries.values().filter(local)
    }

    /// Reads the local models as they were last listed.
    pub(crate) fn load_local(&mut self, cache_path: &Path) {
        let text = std::fs::read_to_string(local_copy(cache_path)).unwrap_or_default();
        self.set_local(serde_json::from_str(&text).unwrap_or_default(), None);
    }
}

fn local_copy(cache_path: &Path) -> std::path::PathBuf {
    cache_path.with_file_name("local.json")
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
    }
}

async fn answer(request: RequestBuilder) -> Option<Value> {
    let reply = request.timeout(WAIT).send().await.ok()?.error_for_status().ok()?;
    serde_json::from_str(&reply.text().await.ok()?).ok()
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
