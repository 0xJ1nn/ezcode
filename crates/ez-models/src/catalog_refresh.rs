//! Live `models.dev` catalog fetching, parsing, and local cache persistence.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::catalog::{Catalog, ModelEntry};
use crate::effort::Thinks;

/// Default URL serving the live `models.dev` model catalog JSON.
pub const MODELS_DEV_URL: &str = "https://models.dev/api.json";

/// How long a saved copy is used before it is fetched again.
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// Returns the default cache path (`~/.cache/ezcode/catalog-2.json`). The number goes up when an entry changes.
pub fn default_catalog_cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("ezcode").join("catalog-2.json"))
}

/// Parses the `models.dev` provider-keyed JSON document into [`ModelEntry`] records.
pub fn parse_models_dev_json(raw: &str) -> Result<Vec<ModelEntry>, String> {
    let doc: Value = serde_json::from_str(raw).map_err(|e| format!("invalid models.dev JSON: {e}"))?;
    let Some(providers) = doc.as_object() else {
        return Err("models.dev JSON root must be an object".to_owned());
    };
    let mut entries = Vec::new();
    for (provider_id, provider_val) in providers {
        let Some(models) = provider_val.get("models").and_then(Value::as_object) else {
            continue;
        };
        for (model_id, meta) in models {
            let label = meta.get("name").and_then(Value::as_str).unwrap_or(model_id).to_owned();
            let context_window = meta
                .get("limit")
                .and_then(|l| l.get("context"))
                .and_then(Value::as_u64)
                .unwrap_or(128_000);
            let cost = meta.get("cost");
            let input_per_million = cost.and_then(|c| c.get("input")).and_then(Value::as_f64);
            let output_per_million = cost.and_then(|c| c.get("output")).and_then(Value::as_f64);
            let cache_read_per_million = cost.and_then(|c| c.get("cache_read")).and_then(Value::as_f64);
            let cache_write_per_million = cost.and_then(|c| c.get("cache_write")).and_then(Value::as_f64);
            let supports_tools = meta.get("tool_call").and_then(Value::as_bool).unwrap_or(true);
            let local = matches!(provider_id.as_str(), "ollama" | "lmstudio");
            entries.push(ModelEntry {
                provider: provider_id.clone(),
                id: model_id.clone(),
                label,
                context_window,
                input_per_million,
                output_per_million,
                cache_read_per_million,
                cache_write_per_million,
                local,
                supports_tools,
                max_output: meta.pointer("/limit/output").and_then(Value::as_u64),
                thinks: Thinks::from_options(meta.get("reasoning_options")),
            });
        }
    }
    Ok(entries)
}

impl Catalog {
    /// Fetches `url` (default [`MODELS_DEV_URL`]), caches parsed entries at `cache_path`, and merges them.
    pub async fn refresh_from_url(&mut self, url: &str, cache_path: Option<&Path>) -> Result<usize, String> {
        let client = reqwest::Client::builder()
            .build()
            .map_err(|e| format!("http client error: {e}"))?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("catalog request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("catalog request returned HTTP {}", resp.status()));
        }
        let body = resp
            .text()
            .await
            .map_err(|e| format!("cannot read catalog body: {e}"))?;
        let parsed = parse_models_dev_json(&body)?;
        let count = parsed.len();
        if let Some(path) = cache_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string(&parsed) {
                let _ = std::fs::write(path, json);
            }
        }
        for entry in parsed {
            self.entries.insert(format!("{}/{}", entry.provider, entry.id), entry);
        }
        Ok(count)
    }

    /// Refreshes the catalog from [`MODELS_DEV_URL`] when the copy at `cache_path` is missing or a day old.
    /// Returns whether anything was fetched.
    pub async fn refresh(&mut self, cache_path: Option<&Path>) -> Result<bool, String> {
        if cache_path.is_some_and(is_fresh) {
            return Ok(false);
        }
        self.refresh_from_url(MODELS_DEV_URL, cache_path).await.map(|_| true)
    }
}

/// Whether the saved copy is recent enough: prices and models change by the day, not by the hour.
fn is_fresh(path: &Path) -> bool {
    let written = std::fs::metadata(path).and_then(|meta| meta.modified());
    written.is_ok_and(|at| at.elapsed().is_ok_and(|age| age < KEEP))
}

#[cfg(test)]
mod tests {
    use super::{is_fresh, parse_models_dev_json};

    #[test]
    fn a_missing_copy_is_not_fresh_and_a_new_one_is() {
        let path = std::env::temp_dir().join(format!("ez-catalog-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert!(!is_fresh(&path));
        assert!(std::fs::write(&path, "[]").is_ok());
        assert!(is_fresh(&path));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn parses_models_dev_shape_without_inventing_prices() {
        let sample = r#"{
            "anthropic": {
                "models": {
                    "claude-sonnet-5-5": {
                        "name": "Claude Sonnet 5.5",
                        "limit": { "context": 1000000, "output": 128000 },
                        "reasoning_options": [{ "type": "effort", "values": ["low", "medium", "high"] }],
                        "cost": { "input": 2.0, "output": 10.0, "cache_read": 0.2 },
                        "tool_call": true
                    }
                }
            },
            "openrouter": {
                "models": {
                    "qwen3-coder": {
                        "name": "Qwen3 Coder",
                        "limit": { "context": 262144 }
                    }
                }
            }
        }"#;
        let parsed = parse_models_dev_json(sample).unwrap_or_default();
        assert_eq!(parsed.len(), 2);
        let claude = parsed.iter().find(|e| e.id == "claude-sonnet-5-5");
        assert_eq!(claude.and_then(|e| e.input_per_million), Some(2.0));
        assert_eq!(claude.map(|e| e.context_window), Some(1_000_000));
        assert_eq!(claude.and_then(|e| e.max_output), Some(128_000));
        assert_eq!(claude.map(|e| e.thinks.levels.len()), Some(3));
        let qwen = parsed.iter().find(|e| e.id == "qwen3-coder");
        assert_eq!(qwen.and_then(|e| e.input_per_million), None);
    }
}
