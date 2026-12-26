//! Live `models.dev` catalog fetching, parsing, and local cache persistence.
//!
//! A saved copy is used without asking upstream until it is older than the caller allows. Then [`Catalog::refresh`] asks
//! with `If-None-Match` when the copy kept an ETag, and a 304 makes the copy fresh again. A failed
//! fetch keeps the list already in memory and backs off before the next automatic try. A fresh copy
//! another process wrote is read in place of a request. No background daemon revalidates stale copies.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use reqwest::header::{ETAG, IF_NONE_MATCH};
use reqwest::{Response, StatusCode};
use serde::Serialize;

use crate::catalog::{Catalog, SavedCatalog};
use crate::http::describe;

use parse::parse_list;

/// Default URL serving the live `models.dev` model catalog JSON.
pub const MODELS_DEV_URL: &str = "https://models.dev/api.json";

/// How old a saved copy may be, in a window that is open, before upstream is asked whether it changed.
pub const CATALOG_CHECK: Duration = Duration::from_secs(15 * 60);

/// How long the first wait after a failed refresh lasts, in seconds.
const RETRY_BASE: u64 = 60;

/// The longest wait after repeated failed refreshes, in seconds.
const RETRY_MAX: u64 = 60 * 60;

/// How long the catalog request may take to connect.
const CONNECT: Duration = Duration::from_secs(10);

/// How long the whole catalog request may take.
const TOTAL: Duration = Duration::from_secs(60);

/// The largest catalog body ez accepts.
const MAX_BODY: usize = 64 * 1024 * 1024;

/// Waits after a failed refresh before asking upstream again.
#[derive(Debug, Default)]
pub(crate) struct RefreshGate {
    failures: AtomicU32,
    retry_at: AtomicU64,
}

impl RefreshGate {
    /// Whether a failed refresh still keeps upstream from being asked.
    pub(crate) fn blocked(&self, now: u64) -> bool {
        self.retry_at.load(Ordering::Relaxed) > now
    }

    /// Records a failure at `now` and waits longer after each one in a row.
    pub(crate) fn failed(&self, now: u64) {
        let failures = self.failures.fetch_add(1, Ordering::Relaxed) + 1;
        let shift = failures.saturating_sub(1).min(6);
        let delay = RETRY_BASE.saturating_mul(1 << shift).min(RETRY_MAX);
        self.retry_at.store(now.saturating_add(delay), Ordering::Relaxed);
    }

    /// Clears the wait after a refresh reached upstream.
    pub(crate) fn succeeded(&self) {
        self.failures.store(0, Ordering::Relaxed);
        self.retry_at.store(0, Ordering::Relaxed);
    }
}

/// What one fetch did.
enum Fetched {
    /// A new list was parsed and put in place, with this many models.
    Count(usize),
    /// Upstream still has the version ez already holds.
    Unchanged,
}

mod parse;

pub use parse::parse_models_dev_json;

/// Returns the default cache path (`~/.cache/ezcode/catalog-7.json`). The number goes up when an entry changes.
pub fn default_catalog_cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("ezcode").join("catalog-7.json"))
}

impl Catalog {
    /// Fetches the model list at `url`, caches parsed entries at `cache_path`, and puts them in place.
    /// Returns how many models were in a new list, or `0` when upstream said the list is unchanged.
    pub async fn refresh_from_url(&mut self, url: &str, cache_path: Option<&Path>) -> Result<usize, String> {
        match self.fetch(url, cache_path).await {
            Ok(Fetched::Count(count)) => {
                self.refresh_gate.succeeded();
                Ok(count)
            }
            Ok(Fetched::Unchanged) => {
                self.refresh_gate.succeeded();
                Ok(0)
            }
            Err(error) => {
                self.refresh_gate.failed(now_seconds());
                Err(error)
            }
        }
    }

    /// Refreshes the catalog from [`MODELS_DEV_URL`] when the copy at `cache_path` is missing or older than `keep`,
    /// or when another process saved a newer one. A failed request keeps the current list and backs off.
    /// Returns whether the list changed.
    pub async fn refresh(&mut self, cache_path: Option<&Path>, keep: Duration) -> Result<bool, String> {
        if let Some(changed) = self.read_fresh_copy(cache_path, keep).await {
            return Ok(changed);
        }
        self.load_stale_fallback(cache_path).await;
        if self.refresh_gate.blocked(now_seconds()) {
            return Ok(false);
        }
        match self.fetch(MODELS_DEV_URL, cache_path).await {
            Ok(Fetched::Count(_)) => {
                self.refresh_gate.succeeded();
                Ok(true)
            }
            Ok(Fetched::Unchanged) => {
                self.refresh_gate.succeeded();
                Ok(false)
            }
            Err(error) => {
                self.refresh_gate.failed(now_seconds());
                Err(error)
            }
        }
    }

    async fn read_fresh_copy(&mut self, cache_path: Option<&Path>, keep: Duration) -> Option<bool> {
        let path = cache_path.map(Path::to_path_buf)?;
        let (known, listed) = (self.checked_at, self.is_listed);
        let copy = tokio::task::spawn_blocking(move || fresh_copy(&path, keep, known, listed))
            .await
            .unwrap_or(None);
        let (at, saved) = copy?;
        if let Some(saved) = saved {
            self.replace_list(saved);
            self.checked_at = Some(at);
            return Some(true);
        }
        self.checked_at = Some(at);
        Some(false)
    }

    async fn load_stale_fallback(&mut self, cache_path: Option<&Path>) {
        if self.is_listed {
            return;
        }
        let Some(path) = cache_path.map(Path::to_path_buf) else {
            return;
        };
        let stale = tokio::task::spawn_blocking(move || {
            let at = written_at(&path)?;
            Some((at, read_saved(&path)?))
        })
        .await
        .unwrap_or(None);
        let Some((at, saved)) = stale else {
            return;
        };
        self.replace_list(saved);
        self.checked_at = Some(at);
    }

    async fn fetch(&mut self, url: &str, cache_path: Option<&Path>) -> Result<Fetched, String> {
        let client = reqwest::Client::builder()
            .user_agent(crate::identity::user_agent())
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
            self.checked_at = Some(now_seconds());
            return Ok(Fetched::Unchanged);
        }
        if !resp.status().is_success() {
            return Err(format!("catalog request returned HTTP {}", resp.status()));
        }
        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|tag| tag.to_str().ok())
            .map(str::to_owned);
        let parsed = parse_list(&read_body(resp).await?)?;
        let count = parsed.models.len();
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
        self.checked_at = Some(now_seconds());
        Ok(Fetched::Count(count))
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

/// When the saved copy was written if it is fresh, and what is in it when the copy is not the one already held.
fn fresh_copy(path: &Path, keep: Duration, known: Option<u64>, listed: bool) -> Option<(u64, Option<SavedCatalog>)> {
    let at = written_at(path).filter(|_| is_fresh(path, keep))?;
    if listed && known.is_some_and(|known| at <= known) {
        return Some((at, None));
    }
    Some((at, Some(read_saved(path)?)))
}

/// The saved copy, when it is there and whole.
pub(crate) fn read_saved(path: &Path) -> Option<SavedCatalog> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// When the saved copy was last written, in seconds since 1970.
pub(crate) fn written_at(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(seconds)
}

fn now_seconds() -> u64 {
    seconds(SystemTime::now()).unwrap_or(0)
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
