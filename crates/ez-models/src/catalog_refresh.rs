//! Live `models.dev` catalog fetching, parsing, and local cache persistence.

use std::fmt::{self, Formatter};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserializer;
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;

use crate::catalog::{Catalog, ModelEntry};
use crate::effort::Thinks;
use crate::local::local_address;

/// Default URL serving the live `models.dev` model catalog JSON.
pub const MODELS_DEV_URL: &str = "https://models.dev/api.json";

/// How long a saved copy is used before it is fetched again.
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// Returns the default cache path (`~/.cache/ezcode/catalog-3.json`). The number goes up when an entry changes.
pub fn default_catalog_cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("ezcode").join("catalog-3.json"))
}

/// Parses the `models.dev` provider-keyed JSON document into [`ModelEntry`] records.
///
/// The document is large and most of it is not needed, so each model is read, kept or dropped before the next one.
pub fn parse_models_dev_json(raw: &str) -> Result<Vec<ModelEntry>, String> {
    let mut entries = Vec::new();
    let mut reader = serde_json::Deserializer::from_str(raw);
    let read = Providers(&mut entries).deserialize(&mut reader);
    read.map_err(|e| format!("invalid models.dev JSON: {e}"))?;
    Ok(entries)
}

/// The whole document: providers by name.
struct Providers<'a>(&'a mut Vec<ModelEntry>);

/// One provider, of which only `models` is read.
struct Provider<'a>(&'a mut Vec<ModelEntry>, String);

/// The models of one provider, by name.
struct Models<'a>(&'a mut Vec<ModelEntry>, String);

impl<'de> DeserializeSeed<'de> for Providers<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Providers<'_> {
    type Value = ();
    fn expecting(&self, out: &mut Formatter) -> fmt::Result {
        out.write_str("an object of providers")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            // What a server of the user has installed, only that server knows.
            if local_address(&name).is_some() {
                map.next_value::<IgnoredAny>()?;
            } else {
                map.next_value_seed(Provider(self.0, name))?;
            }
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Provider<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Provider<'_> {
    type Value = ();
    fn expecting(&self, out: &mut Formatter) -> fmt::Result {
        out.write_str("a provider")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(field) = map.next_key::<String>()? {
            if field == "models" {
                map.next_value_seed(Models(self.0, self.1.clone()))?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Models<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Models<'_> {
    type Value = ();
    fn expecting(&self, out: &mut Formatter) -> fmt::Result {
        out.write_str("an object of models")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some((id, meta)) = map.next_entry::<String, Value>()? {
            self.0.push(entry(&self.1, id, &meta));
        }
        Ok(())
    }
}

fn entry(provider: &str, id: String, meta: &Value) -> ModelEntry {
    // The list has its own name for the provider that ez calls `bedrock`.
    let provider = if provider == "amazon-bedrock" {
        "bedrock"
    } else {
        provider
    };
    let price = |name: &str| meta.get("cost").and_then(|cost| cost.get(name)).and_then(Value::as_f64);
    let limit = |name: &str| {
        meta.get("limit")
            .and_then(|limit| limit.get(name))
            .and_then(Value::as_u64)
    };
    ModelEntry {
        provider: provider.to_owned(),
        label: meta.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned(),
        id,
        context_window: limit("context").unwrap_or(128_000),
        input_per_million: price("input"),
        output_per_million: price("output"),
        cache_read_per_million: price("cache_read"),
        cache_write_per_million: price("cache_write"),
        local: false,
        supports_tools: meta.get("tool_call").and_then(Value::as_bool).unwrap_or(true),
        max_input: limit("input"),
        reads_images: meta
            .pointer("/modalities/input")
            .and_then(Value::as_array)
            .map(|kinds| kinds.iter().any(|kind| kind == "image")),
        max_output: limit("output"),
        thinks: Thinks::from_options(meta.get("reasoning_options")),
    }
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
            save(path, &parsed);
        }
        self.merge(parsed);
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

/// Saves the entries piece by piece, and puts them in place only when they are complete.
pub(crate) fn save(path: &Path, entries: &[ModelEntry]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let part = path.with_extension(format!("{}.part", std::process::id()));
    let written = std::fs::File::create(&part).and_then(|file| {
        let mut file = BufWriter::new(file);
        serde_json::to_writer(&mut file, entries)?;
        file.flush()
    });
    if written.and_then(|()| std::fs::rename(&part, path)).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

/// Whether the saved copy is recent enough: prices and models change by the day, not by the hour.
fn is_fresh(path: &Path) -> bool {
    let written = std::fs::metadata(path).and_then(|meta| meta.modified());
    written.is_ok_and(|at| at.elapsed().is_ok_and(|age| age < KEEP))
}

#[cfg(test)]
mod tests {
    use super::{is_fresh, parse_models_dev_json, save};
    use crate::catalog::Catalog;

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
                        "modalities": { "input": ["text", "image"] },
                        "tool_call": true
                    }
                }
            },
            "amazon-bedrock": { "models": { "anthropic.claude-sonnet-5-5": {} } },
            "openrouter": {
                "models": {
                    "qwen3-coder": {
                        "name": "Qwen3 Coder",
                        "limit": { "context": 262144, "input": 200000 }
                    }
                }
            }
        }"#;
        let parsed = parse_models_dev_json(sample).unwrap_or_default();
        assert_eq!(parsed.len(), 3);
        assert!(parsed.iter().any(|e| e.provider == "bedrock"));
        let claude = parsed.iter().find(|e| e.id == "claude-sonnet-5-5");
        assert_eq!(claude.and_then(|e| e.input_per_million), Some(2.0));
        assert_eq!(claude.map(|e| e.context_window), Some(1_000_000));
        assert_eq!(claude.and_then(|e| e.max_output), Some(128_000));
        assert_eq!(claude.and_then(|e| e.reads_images), Some(true));
        assert_eq!(claude.map(|e| e.thinks.levels.len()), Some(3));
        let qwen = parsed.iter().find(|e| e.id == "qwen3-coder");
        assert_eq!(qwen.and_then(|e| e.input_per_million), None);
        assert_eq!(qwen.and_then(|e| e.max_input), Some(200_000));
        assert_eq!(qwen.and_then(|e| e.reads_images), None);
    }

    #[test]
    fn a_saved_list_reads_back_the_same() {
        let folder = std::env::temp_dir().join(format!("ez-catalog-saved-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&folder).is_ok());
        let path = folder.join("list.json");
        let mut catalog = Catalog::builtin();
        save(&path, &catalog.entries.values().cloned().collect::<Vec<_>>());
        let read = Catalog::load(Some(&path), None);
        assert_eq!(read.entries, catalog.entries);
        assert_eq!(std::fs::read_dir(&folder).map(Iterator::count).ok(), Some(1));
        let copy = catalog.clone();
        catalog.merge(Vec::new());
        assert_eq!(copy.entries, catalog.entries);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn parts_that_are_not_needed_are_passed_over_and_a_broken_document_is_an_error() {
        let sample = r#"{ "a": { "doc": { "models": 1 }, "models": { "m": { "limit": null, "cost": "free" } }, "env": [1] },
            "b": { "name": "no models" } }"#;
        let parsed = parse_models_dev_json(sample).unwrap_or_default();
        assert_eq!(parsed.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["m"]);
        assert!(parse_models_dev_json("[]").is_err());
        assert!(parse_models_dev_json(r#"{ "a": { "models": { "m": {} "#).is_err());
    }
}
