//! The search tool: ripgrep's walker, ignore rules and line matcher over the project.

use crate::project;
use crate::tool::{ClosedFiles, Context, Tool, text_result};
use ez_protocol::ToolResult;
use grep_regex::RegexMatcher;
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use ignore::overrides::{Override, OverrideBuilder};
use ignore::{DirEntry, WalkBuilder, WalkState};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BinaryHeap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// The most matching lines a call returns.
const MAX_MATCHES: usize = 200;
/// The most file paths a call returns.
const MAX_PATHS: usize = 500;
/// The longest line a call returns, with the ellipsis counted.
const MAX_LINE_CHARS: usize = 300;
/// The directory the walk never enters, whatever the glob selects.
const GIT_DIR: &str = ".git";

/// The arguments a model sends to `search`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SearchInput {
    /// A regular expression matched line by line, case-sensitively.
    pattern: Option<String>,
    /// The file or directory to search, from the project directory; all of it by default.
    path: Option<String>,
    /// A glob the file's path must match, or with a leading `!`, must not match.
    glob: Option<String>,
}

/// Finds text or files in the project, skipping what its ignore files leave out.
#[derive(Debug, Default, Clone, Copy)]
pub struct SearchTool;

impl Tool for SearchTool {
    fn name(&self) -> &'static str {
        "search"
    }

    fn description(&self) -> &'static str {
        "Search the project for a regular expression, or list the files a glob selects."
    }

    fn input_schema(&self) -> Value {
        crate::tool::input_schema::<SearchInput>()
    }

    fn parallel_safe(&self, _input: &Value) -> bool {
        true
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(search(input, ctx).await)
    }
}

async fn search(input: Value, ctx: &Context) -> Result<String, String> {
    let SearchInput { pattern, path, glob } =
        serde_json::from_value(input).map_err(|error| format!("search takes {{ pattern?, path?, glob? }}: {error}"))?;
    if pattern.is_none() && glob.is_none() {
        return Err("search needs a pattern or a glob; this call gave neither".to_owned());
    }
    project::check_cancelled(ctx)?;
    let root = project::root(ctx).await?;
    let base = match &path {
        Some(path) => project::existing(ctx, path).await?,
        None => root.clone(),
    };
    if tokio::fs::metadata(&base).await.is_ok_and(|meta| meta.is_file()) {
        let relative = shown_relative(base.strip_prefix(&root).unwrap_or(&base));
        if ctx.closed.contains(&relative) {
            return Ok("no matches".to_owned());
        }
    }
    let wanted = match &pattern {
        Some(pattern) => Wanted::Matches(
            RegexMatcher::new(pattern).map_err(|error| format!("the pattern {pattern} does not parse: {error}"))?,
        ),
        None => Wanted::Paths,
    };
    let mut globs = OverrideBuilder::new(&root);
    if let Some(glob) = &glob {
        globs
            .add(glob)
            .map_err(|error| format!("the glob {glob} does not parse: {error}"))?;
    }
    let globs = globs
        .build()
        .map_err(|error| format!("the glob does not parse: {error}"))?;
    let call = Search {
        root,
        base,
        wanted,
        globs,
        closed: ctx.closed.clone(),
    };
    let cancel = ctx.cancel.clone();
    let text = tokio::task::spawn_blocking(move || call.run(&cancel))
        .await
        .map_err(|error| format!("the search did not finish: {error}"))??;
    project::check_cancelled(ctx)?;
    Ok(text)
}

/// A project path with forward slashes, as the model and the closed-file rules see it.
fn shown_relative(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// What one call asks for: the lines matching an expression, or the paths a glob selects.
enum Wanted {
    Matches(RegexMatcher),
    Paths,
}

/// One search, ready to run on a blocking thread.
struct Search {
    root: PathBuf,
    base: PathBuf,
    wanted: Wanted,
    globs: Override,
    /// Files a rule keeps from the model, which are passed over.
    closed: ClosedFiles,
}

impl Search {
    fn run(&self, cancel: &CancellationToken) -> Result<String, String> {
        let collector = self.walk(cancel);
        let Ok(mut collected) = collector.lock() else {
            return Err("the search could not read its results".to_owned());
        };
        let mut found = std::mem::take(&mut collected.kept).into_vec();
        found.sort();
        let mut lines = match &self.wanted {
            Wanted::Matches(_) => {
                let mut lines = Vec::new();
                let mut current: &str = "";
                for item in &found {
                    if item.path != current {
                        lines.push(item.path.clone());
                        current = &item.path;
                    }
                    lines.push(format!("{}: {}", item.line, item.text));
                }
                lines
            }
            Wanted::Paths => found.iter().map(|item| item.path.clone()).collect(),
        };
        if lines.is_empty() {
            lines.push("no matches".to_owned());
        }
        let left = collected.total.saturating_sub(found.len() as u64);
        if left > 0 {
            lines.push(format!("{} shown, {left} left out; narrow the search", found.len()));
        }
        match collected.unreadable {
            0 => {}
            1 => lines.push("1 path could not be read".to_owned()),
            paths => lines.push(format!("{paths} paths could not be read")),
        }
        Ok(lines.join("\n"))
    }

    /// Walks in parallel, keeping the first results in path order and counting the rest.
    fn walk(&self, cancel: &CancellationToken) -> Arc<Mutex<Collector>> {
        let limit = match &self.wanted {
            Wanted::Matches(_) => MAX_MATCHES,
            Wanted::Paths => MAX_PATHS,
        };
        let collector = Arc::new(Mutex::new(Collector::new(limit)));
        let mut builder = WalkBuilder::new(&self.base);
        builder.hidden(false).follow_links(false).require_git(false);
        // The walker's own overrides would let a glob bring ignored files back, so it filters here.
        let globs = self.globs.clone();
        builder.filter_entry(move |entry| {
            let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
            entry.file_name() != GIT_DIR && !globs.matched(entry.path(), is_dir).is_ignore()
        });
        let root = &self.root;
        let wanted = &self.wanted;
        let closed = &self.closed;
        builder.build_parallel().run(|| {
            let mut searcher = SearcherBuilder::new()
                .binary_detection(BinaryDetection::quit(0))
                .build();
            let collector = Arc::clone(&collector);
            let cancel = cancel.clone();
            Box::new(move |entry: Result<DirEntry, ignore::Error>| {
                if cancel.is_cancelled() {
                    return WalkState::Quit;
                }
                let Ok(entry) = entry else {
                    if let Ok(mut held) = collector.lock() {
                        held.unreadable += 1;
                    }
                    return WalkState::Continue;
                };
                if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                    return WalkState::Continue;
                }
                let Ok(relative) = entry.path().strip_prefix(root) else {
                    return WalkState::Continue;
                };
                let relative = shown_relative(relative);
                if closed.contains(&relative) {
                    return WalkState::Continue;
                }
                match wanted {
                    Wanted::Paths => {
                        if let Ok(mut held) = collector.lock() {
                            held.keep(Found {
                                path: relative,
                                line: 0,
                                text: String::new(),
                            });
                        }
                    }
                    Wanted::Matches(matcher) => {
                        let sink = FileMatches {
                            collector: &collector,
                            path: relative,
                            cancel: cancel.clone(),
                        };
                        if searcher.search_path(matcher, entry.path(), sink).is_err() {
                            // A file the walk listed but cannot open is counted, not fatal.
                            if let Ok(mut held) = collector.lock() {
                                held.unreadable += 1;
                            }
                        }
                    }
                }
                WalkState::Continue
            })
        });
        collector
    }
}

/// One matching line of one file, or one path a glob selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    path: String,
    line: u64,
    text: String,
}

impl Ord for Found {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.path, self.line, &self.text).cmp(&(&other.path, other.line, &other.text))
    }
}

impl PartialOrd for Found {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The first results in path order, and how many the walk saw.
struct Collector {
    limit: usize,
    kept: BinaryHeap<Found>,
    total: u64,
    unreadable: u64,
}

impl Collector {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            kept: BinaryHeap::new(),
            total: 0,
            unreadable: 0,
        }
    }

    /// Keeps a result while it can still be among the first `limit` in path order.
    fn keep(&mut self, found: Found) {
        self.total += 1;
        self.kept.push(found);
        if self.kept.len() > self.limit {
            self.kept.pop();
        }
    }
}

/// Adds one file's matching lines to the collector, stopping once the call is cancelled.
struct FileMatches<'a> {
    collector: &'a Arc<Mutex<Collector>>,
    path: String,
    cancel: CancellationToken,
}

impl Sink for FileMatches<'_> {
    type Error = std::io::Error;

    fn matched(&mut self, _searcher: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, std::io::Error> {
        let Some(line) = mat.line_number() else {
            return Ok(true);
        };
        let found = Found {
            path: self.path.clone(),
            line,
            text: cut(mat.bytes()),
        };
        if let Ok(mut held) = self.collector.lock() {
            held.keep(found);
        }
        Ok(!self.cancel.is_cancelled())
    }
}

/// One line of a file, without its terminator and cut to what a call returns.
fn cut(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_end_matches(['\r', '\n']);
    if text.chars().count() <= MAX_LINE_CHARS {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(MAX_LINE_CHARS - 1).collect();
    cut.push('…');
    cut
}
