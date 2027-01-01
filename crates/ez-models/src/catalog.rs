//! Model catalog, what a model costs, and what switching does to the cache.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use ez_protocol::{ImageType, ModelEntry, ModelId, ModelList, ProviderEntry};
use serde::{Deserialize, Serialize};

use crate::catalog_refresh::{RefreshGate, read_saved, save, written_at};
use crate::local::{local_address, local_copy};
use crate::provider::{Limits, compact_at};
use crate::providers::{builtin_providers, key_envs_for, key_variable, trusted_address};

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
    /// The models and providers themselves: what a window shows.
    pub list: ModelList,
    /// Keys of models a configured server named, kept apart from the list.
    pub(crate) configured: Arc<BTreeSet<String>>,
    /// What upstream calls the version of the list that is here.
    pub(crate) etag: Option<String>,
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
            catalog.list.checked_at = written_at(path);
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
            list: ModelList {
                providers: Arc::new(providers),
                ..ModelList::default()
            },
            configured: Arc::new(BTreeSet::new()),
            etag: None,
            refresh_gate: Arc::new(RefreshGate::default()),
        }
    }

    /// Puts a new list in place of the old one, so what upstream dropped is gone here too. The models that servers
    /// of the user named stay.
    pub(crate) fn replace_list(&mut self, saved: SavedCatalog) {
        let own: Vec<ModelEntry> = self.local_models().cloned().collect();
        self.list.entries = Arc::default();
        self.list.merge(saved.models);
        let missing = |entry: &ModelEntry| self.list.get(&entry.model_id()).is_none();
        let own = own.into_iter().filter(missing).collect();
        self.list.merge(own);
        self.list.providers = Self::builtin().list.providers;
        self.merge_providers(saved.providers);
        self.list.is_listed = true;
        self.etag = saved.etag;
    }

    /// Merges a JSON array of `ModelEntry` records, or a saved catalog, into the catalog.
    pub fn merge_json(&mut self, text: &str) {
        if let Ok(list) = serde_json::from_str::<Vec<ModelEntry>>(text) {
            self.list.merge(list);
        } else if let Ok(saved) = serde_json::from_str::<SavedCatalog>(text) {
            self.list.merge(saved.models);
            self.merge_providers(saved.providers);
        }
    }

    /// Adds providers from the list. A built-in one keeps what ez knows about it and only gets its page.
    pub fn merge_providers(&mut self, list: Vec<ProviderEntry>) {
        let builtin: BTreeSet<String> = builtin_providers().map(|entry| entry.id).collect();
        let providers = Arc::make_mut(&mut self.list.providers);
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
            entry.key_env = entry
                .key_env
                .filter(|name| key_variable(&entry.id, name))
                .or_else(|| key_envs_for(&entry.id).first().map(|name| (*name).to_owned()));
            providers.insert(entry.id.clone(), entry);
        }
    }

    /// Drops cached models of configured servers whose provider is no longer in `active`, updating the local cache.
    pub fn prune_configured(&mut self, active: &BTreeSet<String>, cache_path: Option<&Path>) -> bool {
        let stale: Vec<String> = self
            .configured
            .iter()
            .filter(|key| {
                self.list
                    .entries
                    .get(*key)
                    .is_none_or(|entry| !active.contains(&entry.provider))
            })
            .cloned()
            .collect();
        if stale.is_empty() {
            return false;
        }
        let mut next = (*self.list.entries).clone();
        let mut configured = (*self.configured).clone();
        for key in &stale {
            configured.remove(key);
            next.remove(key);
        }
        if let Some(path) = cache_path {
            let entries: Vec<_> = next
                .iter()
                .filter(|(key, entry)| local_address(&entry.provider).is_some() || configured.contains(*key))
                .map(|(_, entry)| entry.clone())
                .collect();
            save(&local_copy(path), &entries);
        }
        self.list.entries = Arc::new(next);
        self.configured = Arc::new(configured);
        true
    }

    /// What a request to this model has to respect.
    pub fn limits(&self, model: &ModelId) -> Limits {
        let entry = self.list.closest(model);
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
            reads_images: self.list.get(model).and_then(|own| own.reads_images),
            supports_tools: Some(entry.supports_tools),
            ..by_provider
        }
    }

    /// Where a conversation with this model is compacted when its replies may be `max_output` tokens long.
    pub fn compact_at(&self, model: &ModelId, max_output: Option<u64>) -> Option<u64> {
        let entry = self.list.closest(model)?;
        compact_at(entry.context_window, entry.max_input, max_output)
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
