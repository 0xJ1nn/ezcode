//! Live `models.dev` catalog fetching, parsing, and local cache persistence.

use std::fmt::{self, Formatter};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use reqwest::header::{ETAG, IF_NONE_MATCH};
use reqwest::{Response, StatusCode};
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde::{Deserializer, Serialize};
use serde_json::Value;

use crate::catalog::{Catalog, ModelEntry, SavedCatalog};
use crate::effort::Thinks;
use crate::http::describe;
use crate::local::local_address;
use crate::providers::{ProviderEntry, format_for_npm, key_variable, trusted_address};

/// Default URL serving the live `models.dev` model catalog JSON.
pub const MODELS_DEV_URL: &str = "https://models.dev/api.json";

/// How old a saved copy may be, in a window that is open, before upstream is asked whether it changed.
pub const CATALOG_CHECK: Duration = Duration::from_secs(15 * 60);

/// How long the catalog request may take to connect.
const CONNECT: Duration = Duration::from_secs(10);

/// How long the whole catalog request may take.
const TOTAL: Duration = Duration::from_secs(60);

/// The largest catalog body ez accepts.
const MAX_BODY: usize = 64 * 1024 * 1024;

/// Returns the default cache path (`~/.cache/ezcode/catalog-5.json`). The number goes up when an entry changes.
pub fn default_catalog_cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("ezcode").join("catalog-5.json"))
}

/// The models and providers read from a `models.dev` document.
struct ParsedCatalog {
    models: Vec<ModelEntry>,
    providers: Vec<ProviderEntry>,
}

/// Parses the `models.dev` provider-keyed JSON document into [`ModelEntry`] records.
///
/// The document is large and most of it is not needed, so each model is read, kept or dropped before the next one.
pub fn parse_models_dev_json(raw: &str) -> Result<Vec<ModelEntry>, String> {
    parse_list(raw).map(|list| list.models)
}

fn parse_list(raw: &str) -> Result<ParsedCatalog, String> {
    let mut out = ParsedCatalog {
        models: Vec::new(),
        providers: Vec::new(),
    };
    let mut reader = serde_json::Deserializer::from_str(raw);
    let read = Providers(&mut out).deserialize(&mut reader);
    read.map_err(|e| format!("invalid models.dev JSON: {e}"))?;
    reader.end().map_err(|e| format!("invalid models.dev JSON: {e}"))?;
    Ok(out)
}

/// The whole document: providers by name.
struct Providers<'a>(&'a mut ParsedCatalog);

/// One provider, of which `models`, `api`, `npm`, `name`, `env` and `doc` are read.
struct Provider<'a> {
    out: &'a mut ParsedCatalog,
    id: String,
}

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
                map.next_value_seed(Provider { out: self.0, id: name })?;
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
        let mut api = None;
        let mut npm = None;
        let mut name = None;
        let mut env = Value::Null;
        let mut docs = Value::Null;
        while let Some(field) = map.next_key::<String>()? {
            match field.as_str() {
                "models" => map.next_value_seed(Models(&mut self.out.models, self.id.clone()))?,
                "api" => api = map.next_value::<Option<String>>()?,
                "npm" => npm = map.next_value::<Option<String>>()?,
                "name" => name = map.next_value::<Option<String>>()?,
                // Nice to have, so in a shape of its own it only goes missing.
                "env" => env = map.next_value()?,
                "doc" => docs = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let id = provider_id(&self.id).to_owned();
        let name = name.unwrap_or_else(|| id.clone());
        self.out.providers.push(ProviderEntry {
            id,
            name,
            address: api.as_deref().and_then(trusted_address),
            format: format_for_npm(npm.as_deref().unwrap_or("")),
            key_env: env
                .as_array()
                .and_then(|names| names.iter().filter_map(Value::as_str).find(|name| key_variable(name)))
                .map(str::to_owned),
            docs: docs.as_str().and_then(trusted_address),
        });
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

fn provider_id(name: &str) -> &str {
    // The list has its own name for the provider that ez calls `bedrock`.
    if name == "amazon-bedrock" { "bedrock" } else { name }
}

fn entry(provider: &str, id: String, meta: &Value) -> ModelEntry {
    let provider = provider_id(provider);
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
        released: meta.get("release_date").and_then(Value::as_str).map(str::to_owned),
    }
}

impl Catalog {
    /// Fetches `url` (default [`MODELS_DEV_URL`]) unless it is still what this catalog holds, keeps a copy at
    /// `cache_path`, and puts it in place of the list. Returns whether the list was replaced.
    pub async fn refresh_from_url(&mut self, url: &str, cache_path: Option<&Path>) -> Result<bool, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT)
            .timeout(TOTAL)
            .build()
            .map_err(|e| format!("http client error: {}", describe(&e)))?;
        let mut request = client.get(url);
        if let Some(etag) = self.etag.as_deref().filter(|_| self.is_listed) {
            request = request.header(IF_NONE_MATCH, etag);
        }
        let resp = request
            .send()
            .await
            .map_err(|e| format!("catalog request failed: {}", describe(&e)))?;
        if resp.status() == StatusCode::NOT_MODIFIED {
            if let Some(path) = cache_path.map(Path::to_path_buf) {
                let _ = tokio::task::spawn_blocking(move || mark_fresh(&path)).await;
            }
            self.checked_at = seconds(SystemTime::now());
            return Ok(false);
        }
        if !resp.status().is_success() {
            return Err(format!("catalog request returned HTTP {}", resp.status()));
        }
        let etag = resp.headers().get(ETAG).and_then(|tag| tag.to_str().ok());
        let etag = etag.map(str::to_owned);
        let parsed = parse_list(&read_body(resp).await?)?;
        let saved = SavedCatalog {
            models: parsed.models,
            providers: parsed.providers,
            etag,
        };
        let saved = if let Some(path) = cache_path.map(Path::to_path_buf) {
            tokio::task::spawn_blocking(move || {
                save(&path, &saved);
                saved
            })
            .await
            .map_err(|e| format!("cannot save catalog: {e}"))?
        } else {
            saved
        };
        self.replace_list(saved);
        self.checked_at = seconds(SystemTime::now());
        Ok(true)
    }

    /// Asks [`MODELS_DEV_URL`] for changes when the copy at `cache_path` is missing or older than `keep`.
    /// Returns whether the list was replaced.
    pub async fn refresh(&mut self, cache_path: Option<&Path>, keep: Duration) -> Result<bool, String> {
        // A copy that could not be read is fetched again. Every window asks, so the file is only read when another
        // ez has saved it since.
        if let Some(path) = cache_path.filter(|_| self.is_listed).map(Path::to_path_buf) {
            let known = self.checked_at;
            let copy = tokio::task::spawn_blocking(move || fresh_copy(&path, keep, known)).await;
            if let Some((at, newer)) = copy.ok().flatten() {
                let is_newer = newer.is_some();
                if let Some(saved) = newer {
                    self.replace_list(saved);
                }
                self.checked_at = Some(at);
                return Ok(is_newer);
            }
        }
        self.refresh_from_url(MODELS_DEV_URL, cache_path).await
    }
}

async fn read_body(mut resp: Response) -> Result<String, String> {
    if resp.content_length().is_some_and(|len| len > MAX_BODY as u64) {
        return Err(format!("catalog body is larger than {MAX_BODY} bytes"));
    }
    let mut body = Vec::new();
    while let Some(piece) = resp
        .chunk()
        .await
        .map_err(|e| format!("cannot read catalog body: {}", describe(&e)))?
    {
        if body.len().saturating_add(piece.len()) > MAX_BODY {
            return Err(format!("catalog body is larger than {MAX_BODY} bytes"));
        }
        body.extend_from_slice(&piece);
    }
    String::from_utf8(body).map_err(|e| format!("catalog body is not UTF-8: {e}"))
}

static SAVES: AtomicUsize = AtomicUsize::new(0);

/// Saves `value` piece by piece, and puts it in place only when it is complete.
pub(crate) fn save<T: Serialize>(path: &Path, value: &T) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Two windows can save at the same time.
    let turn = SAVES.fetch_add(1, Ordering::Relaxed);
    let part = path.with_extension(format!("{}-{turn}.part", std::process::id()));
    let written = std::fs::File::create(&part).and_then(|file| {
        let mut file = BufWriter::new(file);
        serde_json::to_writer(&mut file, value)?;
        file.flush()
    });
    if written.and_then(|()| std::fs::rename(&part, path)).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

/// Whether the saved copy is recent enough.
fn is_fresh(path: &Path, keep: Duration) -> bool {
    let written = std::fs::metadata(path).and_then(|meta| meta.modified());
    written.is_ok_and(|at| at.elapsed().is_ok_and(|age| age < keep))
}

/// When the saved copy was written if that is less than `keep` ago, and what is in it if that is after `known`.
fn fresh_copy(path: &Path, keep: Duration, known: Option<u64>) -> Option<(u64, Option<SavedCatalog>)> {
    let at = written_at(path).filter(|_| is_fresh(path, keep))?;
    if known.is_some_and(|known| at <= known) {
        return Some((at, None));
    }
    Some((at, Some(read_saved(path)?)))
}

/// The saved copy, when it is there and whole.
pub(crate) fn read_saved(path: &Path) -> Option<SavedCatalog> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// When the saved copy was last known to be what upstream has.
pub(crate) fn written_at(path: &Path) -> Option<u64> {
    seconds(std::fs::metadata(path).and_then(|meta| meta.modified()).ok()?)
}

fn seconds(at: SystemTime) -> Option<u64> {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs())
}

/// Notes that upstream still has what is saved here, so nobody asks again for a while.
fn mark_fresh(path: &Path) {
    if let Ok(file) = std::fs::File::options().append(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

#[cfg(test)]
mod tests;
