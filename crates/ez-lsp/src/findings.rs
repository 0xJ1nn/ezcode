//! Diagnostics received from one server, active progress, and whether a change has settled.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ez_protocol::CodeError;
use serde_json::Value;
use tokio::time::Instant;

use crate::uri;

/// Quiet period required after the last message from a server before a change settles.
pub(crate) const QUIET: Duration = Duration::from_millis(400);

/// One diagnostic error with 1-based line and column positions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub(crate) line: u32,
    pub(crate) column: u32,
    pub(crate) message: String,
}

/// One changed open file waiting for diagnostics during a check.
#[derive(Debug, Clone)]
pub(crate) struct WaitTarget {
    pub(crate) path: PathBuf,
    pub(crate) rel_path: String,
    pub(crate) sent_version: i64,
    pub(crate) pull_done: Option<Arc<AtomicBool>>,
}

impl WaitTarget {
    pub(crate) fn pull_finished(&self) -> bool {
        self.pull_done.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire))
    }
}

/// Errors collected from one server for a single check, split into changed and other files.
#[derive(Debug, Default)]
pub(crate) struct Collected {
    pub(crate) changed: Vec<CodeError>,
    pub(crate) other: Vec<CodeError>,
}

#[derive(Debug, Clone, Default)]
struct FileDiagnostics {
    published: Vec<Diagnostic>,
    pulled: Vec<Diagnostic>,
    published_version: Option<i64>,
    published_seq: u64,
    previous_result_id: Option<String>,
}

/// Tracks what one language server has reported so far.
pub(crate) struct Findings {
    files: BTreeMap<PathBuf, FileDiagnostics>,
    progress: HashSet<String>,
    is_ready: bool,
    seq: u64,
    last_activity: Instant,
}

impl Findings {
    /// Creates an empty diagnostic state.
    pub(crate) fn new() -> Self {
        Self {
            files: BTreeMap::new(),
            progress: HashSet::new(),
            is_ready: true,
            seq: 0,
            last_activity: Instant::now(),
        }
    }

    /// Marks that a message arrived from the server just now.
    pub(crate) fn touch_activity(&mut self) {
        self.last_activity = Instant::now();
    }

    /// Sequence number incremented on every accepted diagnostic update.
    pub(crate) fn seq(&self) -> u64 {
        self.seq
    }

    /// Whether the server says that it still works, on a step or on loading the project.
    pub(crate) fn is_busy(&self) -> bool {
        !self.is_ready || !self.progress.is_empty()
    }

    /// When the last message arrived from the server.
    pub(crate) fn last_activity(&self) -> Instant {
        self.last_activity
    }

    /// Removes stored diagnostics for a closed or deleted file.
    pub(crate) fn clear_file(&mut self, path: &Path) {
        self.files.remove(path);
    }

    /// Clears published diagnostics known to belong to an older version than `new_version`.
    pub(crate) fn clear_stale_published(&mut self, path: &Path, new_version: i64) {
        if let Some(entry) = self.files.get_mut(path)
            && entry.published_version.is_some_and(|ver| ver < new_version)
        {
            entry.published.clear();
            entry.published_version = None;
        }
    }

    /// Returns the last pull `resultId` known for `path`, if any.
    pub(crate) fn previous_result_id(&self, path: &Path) -> Option<String> {
        self.files.get(path).and_then(|entry| entry.previous_result_id.clone())
    }

    /// Applies a `textDocument/publishDiagnostics` notification, ignoring older versions.
    pub(crate) fn record_publish(&mut self, params: &Value, open_version: Option<i64>) {
        let Some(uri_str) = params.get("uri").and_then(Value::as_str) else {
            return;
        };
        let Some(path) = uri::uri_to_path(uri_str) else {
            return;
        };
        let version = params.get("version").and_then(Value::as_i64);
        if let (Some(pub_ver), Some(doc_ver)) = (version, open_version)
            && pub_ver < doc_ver
        {
            return;
        }
        let entry = self.files.entry(path).or_default();
        if let (Some(pub_ver), Some(prev_ver)) = (version, entry.published_version)
            && pub_ver < prev_ver
        {
            return;
        }
        let diagnostics = params
            .get("diagnostics")
            .and_then(Value::as_array)
            .map(|items| parse_diagnostics(items))
            .unwrap_or_default();
        self.seq = self.seq.saturating_add(1);
        entry.published = diagnostics;
        entry.published_version = version;
        entry.published_seq = self.seq;
    }

    /// Applies a `textDocument/diagnostic` pull response for `path`.
    pub(crate) fn record_pull(&mut self, path: &Path, result: &Value) {
        let entry = self.files.entry(path.to_path_buf()).or_default();
        let kind = result.get("kind").and_then(Value::as_str);
        if let Some(result_id) = result.get("resultId").and_then(Value::as_str) {
            entry.previous_result_id = Some(result_id.to_owned());
        }
        match kind {
            Some("unchanged") => {}
            Some("full") | None => {
                if let Some(items) = result.get("items").and_then(Value::as_array) {
                    entry.pulled = parse_diagnostics(items);
                }
            }
            Some(_) => {}
        }
        self.seq = self.seq.saturating_add(1);
    }

    /// Forgets what was pulled for `path`, since the server did not say what holds now.
    pub(crate) fn forget_pull(&mut self, path: &Path) {
        if let Some(entry) = self.files.get_mut(path) {
            entry.pulled.clear();
            entry.previous_result_id = None;
        }
    }

    /// Applies a `$/progress` notification.
    pub(crate) fn record_progress(&mut self, params: &Value) {
        let Some(token) = params.get("token") else {
            return;
        };
        let key = token.to_string();
        match params
            .get("value")
            .and_then(|value| value.get("kind"))
            .and_then(Value::as_str)
        {
            Some("begin") => {
                self.progress.insert(key);
            }
            Some("end") => {
                self.progress.remove(&key);
            }
            Some(_) | None => {}
        }
    }

    /// Applies the `experimental/serverStatus` of rust-analyzer. Until it is quiescent, it finds nothing and pauses
    /// between its steps, which looks like code without errors.
    pub(crate) fn record_status(&mut self, params: &Value) {
        if let Some(is_ready) = params.get("quiescent").and_then(Value::as_bool) {
            self.is_ready = is_ready;
        }
    }

    /// Returns whether `target` has an answer belonging to the change started at `start_seq`.
    pub(crate) fn is_answered(&self, target: &WaitTarget, start_seq: u64) -> bool {
        target.pull_finished() || self.is_published(target, start_seq)
    }

    /// Whether the server published what it finds in `target` since that change.
    fn is_published(&self, target: &WaitTarget, start_seq: u64) -> bool {
        let Some(entry) = self.files.get(&target.path) else {
            return false;
        };
        if entry
            .published_version
            .is_some_and(|version| version >= target.sent_version)
        {
            return true;
        }
        entry.published_version.is_none() && entry.published_seq > start_seq
    }

    /// Snapshots existing `(relative_path, message)` errors inside `folder`.
    pub(crate) fn baseline(&self, folder: &Path) -> HashSet<(String, String)> {
        let mut set = HashSet::new();
        for (path, entry) in &self.files {
            let Some(rel) = uri::relative_path(folder, path) else {
                continue;
            };
            for diag in merge_diagnostics(&entry.published, &entry.pulled) {
                set.insert((rel.clone(), diag.message));
            }
        }
        set
    }

    /// Collects errors for answered changed files and newly appearing errors in other files.
    pub(crate) fn collect(
        &self,
        folder: &Path,
        targets: &[WaitTarget],
        start_seq: u64,
        baseline: &HashSet<(String, String)>,
    ) -> Collected {
        let mut out = Collected::default();
        let target_paths: HashSet<&Path> = targets.iter().map(|target| target.path.as_path()).collect();
        for target in targets {
            let Some(entry) = self.files.get(&target.path) else {
                continue;
            };
            // Each half counts only when it is about the file as it is now.
            let published: &[Diagnostic] = if self.is_published(target, start_seq) {
                &entry.published
            } else {
                &[]
            };
            let pulled: &[Diagnostic] = if target.pull_finished() { &entry.pulled } else { &[] };
            for diag in merge_diagnostics(published, pulled) {
                out.changed.push(CodeError {
                    path: target.rel_path.clone(),
                    line: diag.line,
                    column: diag.column,
                    message: diag.message,
                });
            }
        }
        for (path, entry) in &self.files {
            if target_paths.contains(path.as_path()) {
                continue;
            }
            let Some(rel) = uri::relative_path(folder, path) else {
                continue;
            };
            for diag in merge_diagnostics(&entry.published, &entry.pulled) {
                if baseline.contains(&(rel.clone(), diag.message.clone())) {
                    continue;
                }
                out.other.push(CodeError {
                    path: rel.clone(),
                    line: diag.line,
                    column: diag.column,
                    message: diag.message,
                });
            }
        }
        sort_errors(&mut out.changed);
        sort_errors(&mut out.other);
        out
    }
}

fn parse_diagnostics(items: &[Value]) -> Vec<Diagnostic> {
    items.iter().filter_map(parse_one_diagnostic).collect()
}

fn parse_one_diagnostic(item: &Value) -> Option<Diagnostic> {
    if let Some(severity) = item.get("severity")
        && severity.as_u64() != Some(1)
    {
        return None;
    }
    let message = item.get("message")?.as_str()?.trim().to_owned();
    let start = item.get("range")?.get("start")?;
    let line = to_one_based(start.get("line")?.as_u64()?);
    let column = to_one_based(start.get("character")?.as_u64()?);
    Some(Diagnostic { line, column, message })
}

fn to_one_based(zero_based: u64) -> u32 {
    u32::try_from(zero_based.saturating_add(1)).unwrap_or(u32::MAX)
}

fn merge_diagnostics(published: &[Diagnostic], pulled: &[Diagnostic]) -> Vec<Diagnostic> {
    let mut seen = HashSet::new();
    let mut merged = Vec::with_capacity(published.len() + pulled.len());
    for diag in published.iter().chain(pulled.iter()) {
        let key = (diag.line, diag.column, diag.message.as_str());
        if seen.insert(key) {
            merged.push(diag.clone());
        }
    }
    merged
}

pub(crate) fn sort_errors(errors: &mut [CodeError]) {
    errors.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| left.column.cmp(&right.column))
            .then_with(|| left.message.cmp(&right.message))
    });
}
