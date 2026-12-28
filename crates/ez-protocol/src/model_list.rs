//! The models a user can pick from, and the providers that serve them.

use std::collections::BTreeMap;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api_format::ApiFormat;
use crate::effort::Thinks;
use crate::event::{ModelId, TokenUsage};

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

/// One provider: its name, where it answers, and which format it speaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderEntry {
    /// Provider identifier, such as `anthropic`.
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Where requests go, when known.
    pub address: Option<String>,
    /// The wire format it speaks.
    pub format: ApiFormat,
    /// The variable its own documentation keeps the key in, when that is not the one its name gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_env: Option<String>,
    /// Its page about models and keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
}

/// Every model and provider ez knows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelList {
    /// Models by `provider/id`. There are thousands, so every copy of the list shares them.
    pub entries: Arc<BTreeMap<String, ModelEntry>>,
    /// Providers by id, built-in and from the list.
    pub providers: Arc<BTreeMap<String, ProviderEntry>>,
    /// Whether the list itself is here. Before that, a model without an entry may still have one.
    pub is_listed: bool,
    /// When upstream last said what is in the list, in seconds since 1970.
    pub checked_at: Option<u64>,
}

impl ModelList {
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

    /// The entry of a model. One the list does not have under its provider is looked up by name, because the same
    /// model is served in many places and under dated names.
    pub fn closest(&self, model: &ModelId) -> Option<&ModelEntry> {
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

#[cfg(test)]
mod tests {
    use super::{ModelEntry, ModelList};

    #[test]
    fn a_list_comes_out_of_a_line_as_it_went_in() -> Result<(), serde_json::Error> {
        let entry: ModelEntry = serde_json::from_str(
            r#"{"provider":"acme","id":"m1","label":"M1","context_window":200000,"local":false,"supports_tools":true}"#,
        )?;
        let mut list = ModelList {
            is_listed: true,
            checked_at: Some(7),
            ..ModelList::default()
        };
        list.merge(vec![entry]);
        assert_eq!(serde_json::from_str::<ModelList>(&serde_json::to_string(&list)?)?, list);
        Ok(())
    }

    #[test]
    fn a_model_without_a_window_is_refused() {
        let broken = r#"{"entries":{"a/b":{"provider":"a","id":"b","label":"B"}},"providers":{},"is_listed":true}"#;
        assert!(serde_json::from_str::<ModelList>(broken).is_err());
    }
}
