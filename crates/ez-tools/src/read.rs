//! The read tool: numbered lines from a text file inside the project.

use crate::tool::{Context, Tool};
use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// The largest file a call opens, in bytes.
const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// The prefix a NUL byte marks as a binary file.
const BINARY_SNIFF: usize = 8 * 1024;
/// The longest line a call returns, with the ellipsis counted.
const MAX_LINE_CHARS: usize = 2000;
/// The line count a call returns when it names no limit.
const DEFAULT_LINES: usize = 2000;
/// What a call returns when the user stopped the turn before it ran.
const CANCELLED: &str = "the call was cancelled";

/// The arguments a model sends to `read`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReadInput {
    /// The file to read, relative to the project directory or inside it.
    path: String,
    /// The first line to return, counting from 1.
    offset: Option<usize>,
    /// How many lines to return.
    limit: Option<usize>,
}

/// Reads text files with their line numbers, so a model can quote and cite them.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReadTool;

impl Tool for ReadTool {
    fn name(&self) -> &'static str {
        "read"
    }

    fn description(&self) -> &'static str {
        "Read a text file from the project, returning its lines with line numbers."
    }

    fn input_schema(&self) -> Value {
        schemars::schema_for!(ReadInput).to_value()
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        let ReadInput { path, offset, limit } = match serde_json::from_value(input) {
            Ok(input) => input,
            Err(error) => {
                return ToolResult::Error {
                    message: format!("read takes {{ path, offset?, limit? }}: {error}"),
                };
            }
        };
        if ctx.cancel.is_cancelled() {
            return ToolResult::Error {
                message: CANCELLED.to_owned(),
            };
        }
        let root = match tokio::fs::canonicalize(&ctx.cwd).await {
            Ok(root) => root,
            Err(error) => {
                return ToolResult::Error {
                    message: format!("cannot resolve the project directory {}: {error}", ctx.cwd.display()),
                };
            }
        };
        let file = match tokio::fs::canonicalize(root.join(&path)).await {
            Ok(file) => file,
            Err(error) => {
                return ToolResult::Error {
                    message: format!("cannot read {path}: {error}"),
                };
            }
        };
        if !file.starts_with(&root) {
            return ToolResult::Error {
                message: format!("{path} is outside the project directory {}", root.display()),
            };
        }
        let metadata = match tokio::fs::metadata(&file).await {
            Ok(metadata) => metadata,
            Err(error) => {
                return ToolResult::Error {
                    message: format!("cannot read {path}: {error}"),
                };
            }
        };
        if metadata.is_dir() {
            return ToolResult::Error {
                message: format!("{path} is a directory; name a file inside it"),
            };
        }
        if metadata.len() > MAX_BYTES {
            return ToolResult::Error {
                message: format!("{path} is {} bytes; the read tool stops at 10 MB", metadata.len()),
            };
        }
        let bytes = match tokio::fs::read(&file).await {
            Ok(bytes) => bytes,
            Err(error) => {
                return ToolResult::Error {
                    message: format!("cannot read {path}: {error}"),
                };
            }
        };
        if ctx.cancel.is_cancelled() {
            return ToolResult::Error {
                message: CANCELLED.to_owned(),
            };
        }
        if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
            return ToolResult::Error {
                message: format!("{path} is a binary file"),
            };
        }
        ToolResult::Ok {
            output: Value::String(number_lines(&String::from_utf8_lossy(&bytes), offset, limit)),
        }
    }
}

/// The chosen window of the file, numbered, with a note when lines were cut.
fn number_lines(text: &str, offset: Option<usize>, limit: Option<usize>) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = offset.unwrap_or(1).max(1) - 1;
    let count = limit.unwrap_or(DEFAULT_LINES);
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate().skip(start).take(count) {
        let mut text = (*line).to_owned();
        if text.chars().count() > MAX_LINE_CHARS {
            text = line.chars().take(MAX_LINE_CHARS - 1).collect::<String>() + "…";
        }
        out.push(format!("{}\t{text}", index + 1));
    }
    let remaining = lines.len().saturating_sub(start.saturating_add(out.len()));
    if remaining > 0 {
        out.push(match remaining {
            1 => "1 more line".to_owned(),
            remaining => format!("{remaining} more lines"),
        });
    }
    out.join("\n")
}
