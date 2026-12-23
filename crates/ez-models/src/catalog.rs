//! Model catalog, model sets, what a model costs, and what switching does to the cache.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ez_protocol::{ImageType, ModelId, TokenUsage};
use serde::{Deserialize, Serialize};

use crate::effort::{Effort, Thinks};
use crate::provider::{Limits, compact_at};

/// Metadata and per-million-token pricing for one model entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelEntry {
    /// Provider name (`anthropic`, `openai`, `openrouter`, `deepseek`, `ollama`, etc.).
    pub provider: String,
    /// Model identifier inside that provider.
    pub id: String,
    /// Human-readable display label.
    pub label: String,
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

/// Curated model sets available in v0.1 (`Lead and workers` joins with crews in v0.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelSetKind {
    /// Strongest available model.
    Best,
    /// Lower-latency, lower-cost models for routine work.
    FastAndCheap,
    /// Local servers only (Ollama or LM Studio); nothing leaves the machine.
    LocalOnly,
    /// User-defined named set from overrides.
    Custom(String),
}

/// Named model set binding a primary model and an optional allow-list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSet {
    /// Set category.
    pub kind: ModelSetKind,
    /// Display title shown in the picker.
    pub label: String,
    /// Primary model selected when activating the set.
    pub primary: ModelId,
    /// Restricts switching inside the set when non-empty.
    pub allowed: Vec<ModelId>,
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
    let message = if !changed {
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

/// Locally cached model catalog with built-in verified defaults and override merging.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// Entries keyed by `provider/id`. There are thousands, so every copy of the catalog shares them.
    pub entries: Arc<BTreeMap<String, ModelEntry>>,
}

impl Catalog {
    /// Loads built-in defaults, merges cached JSON if present, then applies overrides.
    pub fn load(cache_path: Option<&Path>, overrides_path: Option<&Path>) -> Self {
        let mut catalog = Self::builtin();
        if let Some(path) = cache_path
            && let Ok(text) = std::fs::read_to_string(path)
        {
            catalog.merge_json(&text);
        }
        if let Some(path) = overrides_path
            && let Ok(text) = std::fs::read_to_string(path)
        {
            catalog.merge_json(&text);
        }
        catalog
    }

    /// Returns verified built-in model entries without speculative or stale pricing.
    pub fn builtin() -> Self {
        let defaults = [
            ModelEntry {
                provider: "anthropic".to_owned(),
                id: "claude-sonnet-5-5".to_owned(),
                label: "Claude Sonnet 5.5".to_owned(),
                context_window: 1_000_000,
                input_per_million: Some(2.00),
                output_per_million: Some(10.00),
                cache_read_per_million: Some(0.20),
                cache_write_per_million: None,
                local: false,
                supports_tools: true,
                max_input: None,
                reads_images: None,
                max_output: Some(128_000),
                thinks: Thinks {
                    levels: vec![Effort::Low, Effort::Medium, Effort::High, Effort::Xhigh, Effort::Max],
                    can_stop: false,
                    budget: false,
                },
            },
            ModelEntry {
                provider: "openai".to_owned(),
                id: "gpt-5".to_owned(),
                label: "GPT-5".to_owned(),
                context_window: 400_000,
                input_per_million: None,
                output_per_million: None,
                cache_read_per_million: None,
                cache_write_per_million: None,
                local: false,
                supports_tools: true,
                max_input: None,
                reads_images: None,
                max_output: None,
                thinks: Thinks::default(),
            },
            ModelEntry {
                provider: "openrouter".to_owned(),
                id: "qwen3-coder".to_owned(),
                label: "Qwen3 Coder".to_owned(),
                context_window: 262_144,
                input_per_million: None,
                output_per_million: None,
                cache_read_per_million: None,
                cache_write_per_million: None,
                local: false,
                supports_tools: true,
                max_input: None,
                reads_images: None,
                max_output: None,
                thinks: Thinks::default(),
            },
            ModelEntry {
                provider: "deepseek".to_owned(),
                id: "deepseek-chat".to_owned(),
                label: "DeepSeek Chat".to_owned(),
                context_window: 128_000,
                input_per_million: None,
                output_per_million: None,
                cache_read_per_million: None,
                cache_write_per_million: None,
                local: false,
                supports_tools: true,
                max_input: None,
                reads_images: None,
                max_output: None,
                thinks: Thinks::default(),
            },
            ModelEntry {
                provider: "ollama".to_owned(),
                id: "qwen2.5-coder:14b".to_owned(),
                label: "Qwen2.5 Coder 14B (local)".to_owned(),
                context_window: 32_768,
                input_per_million: None,
                output_per_million: None,
                cache_read_per_million: None,
                cache_write_per_million: None,
                local: true,
                supports_tools: true,
                max_input: None,
                reads_images: None,
                max_output: None,
                thinks: Thinks::default(),
            },
        ];
        let mut entries = BTreeMap::new();
        for entry in defaults {
            entries.insert(format!("{}/{}", entry.provider, entry.id), entry);
        }
        Self {
            entries: Arc::new(entries),
        }
    }

    /// Merges a JSON array of `ModelEntry` records into the catalog.
    pub fn merge_json(&mut self, text: &str) {
        if let Ok(list) = serde_json::from_str::<Vec<ModelEntry>>(text) {
            self.merge(list);
        }
    }

    /// Adds entries, each in place of the one with the same name.
    pub fn merge(&mut self, list: Vec<ModelEntry>) {
        let entries = Arc::make_mut(&mut self.entries);
        for entry in list {
            entries.insert(format!("{}/{}", entry.provider, entry.id), entry);
        }
    }

    /// Looks up one model by `ModelId`.
    pub fn get(&self, model: &ModelId) -> Option<&ModelEntry> {
        self.entries.get(&format!("{}/{}", model.provider, model.id))
    }

    /// What a request to this model has to respect. A model the catalog does not list under its provider is
    /// looked up by name, because the same model is served in many places and under dated names.
    pub fn limits(&self, model: &ModelId) -> Limits {
        let entry = self.get(model).or_else(|| self.by_name(&model.id));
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
            compact_at: compact_at(entry.context_window, entry.max_input, entry.max_output),
            // Under one name some places serve the model with images and others without, so only its own entry counts.
            reads_images: self.get(model).and_then(|own| own.reads_images),
            ..by_provider
        }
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

    /// Returns the default v0.1 model sets (`Best`, `Fast and cheap`, `Local only`).
    pub fn default_sets() -> Vec<ModelSet> {
        vec![
            ModelSet {
                kind: ModelSetKind::Best,
                label: "Best".to_owned(),
                primary: ModelId {
                    provider: "anthropic".to_owned(),
                    id: "claude-sonnet-5-5".to_owned(),
                },
                allowed: Vec::new(),
            },
            ModelSet {
                kind: ModelSetKind::FastAndCheap,
                label: "Fast and cheap".to_owned(),
                primary: ModelId {
                    provider: "deepseek".to_owned(),
                    id: "deepseek-chat".to_owned(),
                },
                allowed: Vec::new(),
            },
            ModelSet {
                kind: ModelSetKind::LocalOnly,
                label: "Local only".to_owned(),
                primary: ModelId {
                    provider: "ollama".to_owned(),
                    id: "qwen2.5-coder:14b".to_owned(),
                },
                allowed: vec![ModelId {
                    provider: "ollama".to_owned(),
                    id: "qwen2.5-coder:14b".to_owned(),
                }],
            },
        ]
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
