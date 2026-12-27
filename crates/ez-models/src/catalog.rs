//! Model catalog, what a model costs, and what switching does to the cache.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ez_protocol::{ImageType, ModelId, TokenUsage};
use serde::{Deserialize, Serialize};

use crate::catalog_refresh::{RefreshGate, read_saved, written_at};
use crate::effort::Thinks;
use crate::provider::{Limits, compact_at};
use crate::providers::{ApiFormat, ProviderEntry, builtin_providers, key_variable, trusted_address};

/// Metadata and per-million-token pricing for one model entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelEntry {
    /// Provider name (`anthropic`, `openai`, `openrouter`, `deepseek`, `ollama`, etc.).
    pub provider: String,
    /// Model identifier inside that provider.
    pub id: String,
    /// Human-readable display label.
    pub label: String,
    /// Where requests for this model go, when the list overrides its provider's address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The wire format this model speaks, when the list overrides its provider's format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<ApiFormat>,
    /// Context window in tokens.
    pub context_window: u64,
    /// USD per 1M input tokens (`None` for local or unpriced models).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_per_million: Option<f64>,
    /// USD per 1M output tokens (`None` for local or unpriced models).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_per_million: Option<f64>,
    /// USD per 1M cached input tokens (`None` if unreported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_per_million: Option<f64>,
    /// USD per 1M input tokens written to the cache (`None` when they cost what other input costs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_per_million: Option<f64>,
    /// True when the model runs locally on the user's machine.
    pub local: bool,
    /// Whether the model accepts tool definitions.
    pub supports_tools: bool,
    /// The longest conversation the provider takes, in tokens, when that is less than the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_input: Option<u64>,
    /// Whether it reads images. Unknown when the source does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads_images: Option<bool>,
    /// The longest reply it can write, in tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output: Option<u64>,
    /// What can be chosen about its thinking.
    #[serde(default)]
    pub thinks: Thinks,
    /// When it came out, as `2026-12-14`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released: Option<String>,
}

impl ModelEntry {
    /// Returns the `ModelId` pair used in requests and events.
    pub fn model_id(&self) -> ModelId {
        ModelId {
            provider: self.provider.clone(),
            id: self.id.clone(),
        }
    }

    /// Estimates USD cost for one turn's `TokenUsage` when pricing is known.
    pub fn cost_usd(&self, usage: TokenUsage) -> Option<f64> {
        let input_rate = self.input_per_million?;
        let output_rate = self.output_per_million?;
        let cache_rate = self.cache_read_per_million.unwrap_or(input_rate * 0.1);
        let write_rate = self.cache_write_per_million.unwrap_or(input_rate);
        let plain = usage.input_tokens.saturating_sub(usage.cache_write_tokens);
        let total = (plain as f64 * input_rate
            + usage.cache_write_tokens as f64 * write_rate
            + usage.output_tokens as f64 * output_rate
            + usage.cache_read_tokens as f64 * cache_rate)
            / 1_000_000.0;
        Some(total)
    }
}

/// Disclosure produced when switching models mid-session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchNotice {
    /// Previous model.
    pub from: ModelId,
    /// Newly selected model.
    pub to: ModelId,
    /// True when the switch invalidates the provider's prompt cache.
    pub cache_reset: bool,
    /// Approximate cached tokens that will be recomputed on the next turn.
    pub cached_tokens_at_risk: u64,
    /// Plain-language disclosure shown to the user.
    pub message: String,
}

/// Evaluates whether switching from `current` to `next` resets cached prompt context.
pub fn switch_model(current: &ModelId, next: &ModelId, cached_tokens: u64) -> SwitchNotice {
    let changed = current != next;
    let cache_reset = changed && cached_tokens > 0;
    let message = if current.id.is_empty() {
        format!("using {}/{}", next.provider, next.id)
    } else if !changed {
        format!("already using {}/{}", next.provider, next.id)
    } else if cache_reset {
        format!(
            "switched {}/{} -> {}/{}; prompt cache resets (~{cached_tokens} cached tokens will be re-read)",
            current.provider, current.id, next.provider, next.id
        )
    } else {
        format!(
            "switched {}/{} -> {}/{}; context kept",
            current.provider, current.id, next.provider, next.id
        )
    };
    SwitchNotice {
        from: current.clone(),
        to: next.clone(),
        cache_reset,
        cached_tokens_at_risk: if cache_reset { cached_tokens } else { 0 },
        message,
    }
}

/// A saved catalog: its models and its providers together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedCatalog {
    pub(crate) models: Vec<ModelEntry>,
    pub(crate) providers: Vec<ProviderEntry>,
    /// What upstream calls this version of the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) etag: Option<String>,
}

/// Locally cached model catalog with built-in providers and override merging.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// Entries keyed by `provider/id`. There are thousands, so every copy of the catalog shares them.
    pub entries: Arc<BTreeMap<String, ModelEntry>>,
    /// Providers by id, built-in and from the list.
    pub providers: Arc<BTreeMap<String, ProviderEntry>>,
    /// Keys of models a configured server named, kept apart from the list.
    pub(crate) configured: Arc<BTreeSet<String>>,
    /// Whether the list itself is here, read from the saved copy or fetched.
    pub(crate) is_listed: bool,
    /// What upstream calls the version of the list that is here.
    pub(crate) etag: Option<String>,
    /// When upstream last said what is in the list, in seconds since 1970.
    pub checked_at: Option<u64>,
    /// Failures that put later refreshes off for a while, shared by copies of this catalog.
    pub(crate) refresh_gate: Arc<RefreshGate>,
}

impl Catalog {
    /// Loads built-in providers, merges the cached catalog if present, then applies overrides.
    pub fn load(cache_path: Option<&Path>, overrides_path: Option<&Path>) -> Self {
        let mut catalog = Self::builtin();
        if let Some(path) = cache_path
            && let Some(saved) = read_saved(path)
        {
            catalog.replace_list(saved);
            catalog.checked_at = written_at(path);
        }
        if let Some(path) = cache_path {
            catalog.load_local(path);
        }
        if let Some(path) = overrides_path
            && let Ok(text) = std::fs::read_to_string(path)
        {
            catalog.merge_json(&text);
        }
        catalog
    }

    /// Returns the built-in providers and no models.
    pub fn builtin() -> Self {
        let providers = builtin_providers().map(|entry| (entry.id.clone(), entry)).collect();
        Self {
            entries: Arc::new(BTreeMap::new()),
            providers: Arc::new(providers),
            configured: Arc::new(BTreeSet::new()),
            is_listed: false,
            etag: None,
            checked_at: None,
            refresh_gate: Arc::new(RefreshGate::default()),
        }
    }

    /// Puts a new list in place of the old one, so what upstream dropped is gone here too. The models that servers
    /// of the user named stay.
    pub(crate) fn replace_list(&mut self, saved: SavedCatalog) {
        let own: Vec<ModelEntry> = self.local_models().cloned().collect();
        self.entries = Arc::default();
        self.merge(saved.models);
        let missing = |entry: &ModelEntry| self.get(&entry.model_id()).is_none();
        let own = own.into_iter().filter(missing).collect();
        self.merge(own);
        self.providers = Self::builtin().providers;
        self.merge_providers(saved.providers);
        self.is_listed = true;
        self.etag = saved.etag;
    }

    /// Merges a JSON array of `ModelEntry` records, or a saved catalog, into the catalog.
    pub fn merge_json(&mut self, text: &str) {
        if let Ok(list) = serde_json::from_str::<Vec<ModelEntry>>(text) {
            self.merge(list);
        } else if let Ok(saved) = serde_json::from_str::<SavedCatalog>(text) {
            self.merge(saved.models);
            self.merge_providers(saved.providers);
        }
    }

    /// Adds entries, each in place of the one with the same name.
    pub fn merge(&mut self, list: Vec<ModelEntry>) {
        let entries = Arc::make_mut(&mut self.entries);
        let named = list
            .into_iter()
            .map(|entry| (format!("{}/{}", entry.provider, entry.id), entry));
        if entries.is_empty() {
            // A map built at once has full nodes. Adding thousands of sorted names one by one leaves them half empty.
            *entries = named.collect();
        } else {
            entries.extend(named);
        }
    }

    /// Adds providers from the list. A built-in one keeps what ez knows about it and only gets its page.
    pub fn merge_providers(&mut self, list: Vec<ProviderEntry>) {
        let builtin: BTreeSet<String> = builtin_providers().map(|entry| entry.id).collect();
        let providers = Arc::make_mut(&mut self.providers);
        for mut entry in list {
            entry.docs = entry.docs.as_deref().and_then(trusted_address);
            if builtin.contains(&entry.id) {
                if let Some(known) = providers.get_mut(&entry.id) {
                    if entry.docs.is_some() {
                        known.docs = entry.docs;
                    }
                    if known.key_env.is_none() {
                        known.key_env = entry.key_env.filter(|name| key_variable(&known.id, name));
                    }
                }
                continue;
            }
            entry.address = entry.address.as_deref().and_then(trusted_address);
            entry.key_env = entry.key_env.filter(|name| key_variable(&entry.id, name));
            providers.insert(entry.id.clone(), entry);
        }
    }

    /// Whether the list of models is here. Before that, a model without an entry may still have one.
    pub fn is_listed(&self) -> bool {
        self.is_listed
    }

    /// Looks up one provider by id.
    pub fn provider(&self, id: &str) -> Option<&ProviderEntry> {
        self.providers.get(id)
    }

    /// The models of one provider, by id.
    pub fn models_of(&self, provider: &str) -> impl Iterator<Item = &ModelEntry> {
        // `0` comes right after `/`, so this is every name that starts with the provider and a slash.
        let names = format!("{provider}/")..format!("{provider}0");
        self.entries.range(names).map(|(_, entry)| entry)
    }

    /// Looks up one model by `ModelId`.
    pub fn get(&self, model: &ModelId) -> Option<&ModelEntry> {
        self.entries.get(&format!("{}/{}", model.provider, model.id))
    }

    /// What a request to this model has to respect. A model the catalog does not list under its provider is
    /// looked up by name, because the same model is served in many places and under dated names.
    pub fn limits(&self, model: &ModelId) -> Limits {
        let entry = self.closest(model);
        let by_provider = Limits {
            max_image: max_image(&model.provider),
            refused_images: refused_images(&model.provider),
            ..Limits::default()
        };
        let Some(entry) = entry else {
            return by_provider;
        };
        Limits {
            thinks: entry.thinks.clone(),
            max_output: entry.max_output,
            context_window: Some(entry.context_window),
            compact_at: compact_at(entry.context_window, entry.max_input, entry.max_output),
            // Under one name some places serve the model with images and others without, so only its own entry counts.
            reads_images: self.get(model).and_then(|own| own.reads_images),
            supports_tools: Some(entry.supports_tools),
            ..by_provider
        }
    }

    /// Where a conversation with this model is compacted when its replies may be `max_output` tokens long.
    pub fn compact_at(&self, model: &ModelId, max_output: Option<u64>) -> Option<u64> {
        let entry = self.closest(model)?;
        compact_at(entry.context_window, entry.max_input, max_output)
    }

    fn closest(&self, model: &ModelId) -> Option<&ModelEntry> {
        self.get(model).or_else(|| self.by_name(&model.id))
    }

    fn by_name(&self, id: &str) -> Option<&ModelEntry> {
        let short = |id: &str| id.rsplit('/').next().unwrap_or(id).to_ascii_lowercase();
        let wanted = short(id);
        let part = |entry: &&ModelEntry| {
            let known = short(&entry.id);
            wanted
                .strip_prefix(&known)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', ':', '@']))
        };
        let same = self.entries.values().filter(part);
        same.max_by_key(|entry| (short(&entry.id).len(), !entry.thinks.levels.is_empty()))
    }
}

/// The most letters of base64 a provider takes for one image, by its documentation.
fn max_image(provider: &str) -> Option<u64> {
    match provider {
        "anthropic" => Some(10_000_000),
        "bedrock" => Some(5_000_000),
        // This is its limit for the whole request.
        "google" | "gemini" => Some(20_000_000),
        _ => None,
    }
}

/// The formats a provider does not name in its documentation.
fn refused_images(provider: &str) -> &'static [ImageType] {
    match provider {
        "google" | "gemini" => &[ImageType::Gif],
        _ => &[],
    }
}
