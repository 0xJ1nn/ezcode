//! The read tool: numbered lines from a text file inside the project.

use crate::project;
use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// The longest line a call returns, with the ellipsis counted.
const MAX_LINE_CHARS: usize = 2000;
/// The line count a call returns when it names no limit.
const DEFAULT_LINES: usize = 2000;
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
        crate::tool::input_schema::<ReadInput>()
    }

    fn parallel_safe(&self, _input: &Value) -> bool {
        true
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(read(input, ctx).await)
    }
}

async fn read(input: Value, ctx: &Context) -> Result<String, String> {
    let ReadInput { path, offset, limit } =
        serde_json::from_value(input).map_err(|error| format!("read takes {{ path, offset?, limit? }}: {error}"))?;
    project::check_cancelled(ctx)?;
    let bytes = project::read_only(ctx, &path).await?;
    project::check_cancelled(ctx)?;
    Ok(number_lines(&String::from_utf8_lossy(&bytes), offset, limit))
}

/// The chosen window of the file, numbered, with notices for cut lines or non-LF endings.
fn number_lines(text: &str, offset: Option<usize>, limit: Option<usize>) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = offset.unwrap_or(1).max(1) - 1;
    let count = limit.unwrap_or(DEFAULT_LINES);
    let mut out = Vec::new();
    let mut truncated_lines = 0usize;
    for (index, line) in lines.iter().enumerate().skip(start).take(count) {
        let mut line_text = (*line).to_owned();
        if line_text.chars().count() > MAX_LINE_CHARS {
            line_text = line.chars().take(MAX_LINE_CHARS - 1).collect::<String>() + "…";
            truncated_lines += 1;
        }
        out.push(format!("{}\t{line_text}", index + 1));
    }
    let shown_end = start.saturating_add(out.len());
    let remaining = lines.len().saturating_sub(shown_end);
    if remaining > 0 {
        let next = shown_end + 1;
        out.push(match remaining {
            1 => format!("1 more line (pass offset: {next} to continue)"),
            remaining => format!("{remaining} more lines (pass offset: {next} to continue)"),
        });
    }
    if truncated_lines > 0 {
        out.push(match truncated_lines {
            1 => format!("[1 line truncated at {MAX_LINE_CHARS} chars]"),
            count => format!("[{count} lines truncated at {MAX_LINE_CHARS} chars]"),
        });
    }
    if let Some(notice) = ending_notice(text) {
        out.push(notice.to_owned());
    }
    out.join("\n")
}

/// Describes non-standard line endings or a missing trailing newline when present.
fn ending_notice(text: &str) -> Option<&'static str> {
    if text.is_empty() {
        return None;
    }
    let bytes = text.as_bytes();
    let mut crlf = false;
    let mut lf = false;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        if at > 0 && bytes[at - 1] == b'\r' {
            crlf = true;
        } else {
            lf = true;
        }
    }
    let no_eof_nl = !text.ends_with('\n');
    match (crlf, lf, no_eof_nl) {
        (true, true, true) => Some("[mixed CRLF/LF line endings; no trailing newline]"),
        (true, true, false) => Some("[mixed CRLF/LF line endings]"),
        (true, false, true) => Some("[CRLF line endings; no trailing newline]"),
        (true, false, false) => Some("[CRLF line endings]"),
        (false, _, true) => Some("[no trailing newline]"),
        (false, _, false) => None,
    }
}
