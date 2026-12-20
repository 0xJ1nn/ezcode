//! The edit tool: exact replacements in a text file, handed back as a unified diff.

use crate::project;
use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use similar::TextDiff;

/// How many places an error lists before it stops.
const MAX_LISTED: usize = 5;
/// The unchanged lines a hunk shows around each change.
const CONTEXT_LINES: usize = 3;
/// The mark some files start with, which an edit leaves in place.
const BOM: &str = "\u{feff}";

/// One replacement: the text to find, and what stands in its place.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Edit {
    /// The text to replace, as the read tool showed it, without line numbers.
    old: String,
    /// The text to put there.
    new: String,
}

/// The arguments a model sends to `edit`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EditInput {
    /// The file to change, relative to the project directory or inside it.
    path: String,
    /// The replacements, each matched against the file as it was before the call.
    edits: Vec<Edit>,
}

/// Changes parts of a text file by exact replacement, returning a diff.
#[derive(Debug, Default, Clone, Copy)]
pub struct EditTool;

impl Tool for EditTool {
    fn name(&self) -> &'static str {
        "edit"
    }

    fn description(&self) -> &'static str {
        "Change parts of a text file by exact replacement, returning a unified diff of the change."
    }

    fn input_schema(&self) -> Value {
        schemars::schema_for!(EditInput).to_value()
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(edit(input, ctx).await)
    }
}

async fn edit(input: Value, ctx: &Context) -> Result<String, String> {
    let EditInput { path, edits } = serde_json::from_value(input)
        .map_err(|error| format!("edit takes {{ path, edits: [{{ old, new }}] }}: {error}"))?;
    check_edits(&edits)?;
    project::check_cancelled(ctx)?;
    let (file, bytes) = project::read_text(ctx, &path).await?;
    project::check_cancelled(ctx)?;
    let name = path.clone();
    let change = tokio::task::spawn_blocking(move || rewrite(&name, &bytes, &edits))
        .await
        .map_err(|error| format!("cannot edit {path}: {error}"))??;
    project::check_cancelled(ctx)?;
    tokio::fs::write(&file, &change.bytes)
        .await
        .map_err(|error| format!("cannot write {path}: {error}"))?;
    Ok(change.diff)
}

/// What a call makes of a file: the bytes to store and the diff that describes them.
struct Change {
    bytes: Vec<u8>,
    diff: String,
}

/// The errors a call raises before it looks at the file.
fn check_edits(edits: &[Edit]) -> Result<(), String> {
    if edits.is_empty() {
        return Err("edit needs at least one edit; send { path, edits: [{ old, new }] }".to_owned());
    }
    for (index, edit) in edits.iter().enumerate() {
        if edit.old.is_empty() {
            return Err(format!("edit {}: old is empty; name the text to replace", index + 1));
        }
        if edit.old == edit.new {
            return Err(format!(
                "edit {}: old and new are the same, so nothing would change",
                index + 1
            ));
        }
    }
    Ok(())
}

/// Decides the new bytes and the diff, off the runtime because a large file takes time.
fn rewrite(path: &str, bytes: &[u8], edits: &[Edit]) -> Result<Change, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| format!("{path} is not valid UTF-8; editing it would damage it"))?;
    let bom = text.starts_with(BOM);
    let body = text.strip_prefix(BOM).unwrap_or(text);
    let endings = endings(body);
    let working = match endings {
        LineEndings::Crlf => body.replace("\r\n", "\n"),
        LineEndings::AsIs => body.to_owned(),
    };
    let edited = apply(&working, endings, edits)?;
    let diff = describe(&working, &edited);
    let stored = match endings {
        LineEndings::Crlf => edited.replace('\n', "\r\n"),
        LineEndings::AsIs => edited,
    };
    let mut out = Vec::with_capacity(stored.len() + BOM.len());
    if bom {
        out.extend_from_slice(BOM.as_bytes());
    }
    out.extend_from_slice(stored.as_bytes());
    Ok(Change { bytes: out, diff })
}

/// How a file's lines end, which decides the text its edits are matched in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineEndings {
    /// Every line feed follows a carriage return, so matching uses plain line feeds.
    Crlf,
    /// Any other file, matched exactly as it is stored.
    AsIs,
}

/// Reads the line endings of a file's text.
fn endings(text: &str) -> LineEndings {
    let bytes = text.as_bytes();
    let mut crlf = false;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        if at == 0 || bytes[at - 1] != b'\r' {
            return LineEndings::AsIs;
        }
        crlf = true;
    }
    if crlf { LineEndings::Crlf } else { LineEndings::AsIs }
}

/// The file with every edit applied at once, each matched against the text as it was.
fn apply(working: &str, endings: LineEndings, edits: &[Edit]) -> Result<String, String> {
    let mut spans = Vec::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        let found = matches(working, endings, edit);
        let [(start, end, new)] = found.as_slice() else {
            if found.is_empty() {
                return Err(format!(
                    "edit {}: old was not found in the file; read the file again and copy the text without line numbers",
                    index + 1
                ));
            }
            return Err(elsewhere(index, working, &found));
        };
        spans.push((*start, *end, new.clone(), index));
    }
    spans.sort_unstable_by_key(|(start, _, _, _)| *start);
    for pair in spans.windows(2) {
        let (left, right) = (&pair[0], &pair[1]);
        if right.0 < left.1 {
            return Err(format!(
                "edits {} and {} overlap; change one so they cover different text",
                left.3 + 1,
                right.3 + 1
            ));
        }
    }
    let mut edited = String::with_capacity(working.len());
    let mut at = 0;
    for (start, end, new, _) in &spans {
        edited.push_str(&working[at..*start]);
        edited.push_str(new);
        at = *end;
    }
    edited.push_str(&working[at..]);
    Ok(edited)
}

/// Every place `old` sits in the text, with the replacement in the line endings of that place.
fn matches(working: &str, endings: LineEndings, edit: &Edit) -> Vec<(usize, usize, String)> {
    let (old, new) = (edit.old.replace("\r\n", "\n"), edit.new.replace("\r\n", "\n"));
    let mut forms = vec![(old, new)];
    // Both endings look the same to the model, so a match in either one counts.
    if endings == LineEndings::AsIs && working.contains("\r\n") && forms[0].0.contains('\n') {
        forms.push((forms[0].0.replace('\n', "\r\n"), forms[0].1.replace('\n', "\r\n")));
    }
    let mut found = Vec::new();
    for (old, new) in forms {
        let places = occurrences(working, &old).into_iter();
        found.extend(places.map(|at| (at, at + old.len(), new.clone())));
    }
    found.sort_unstable_by_key(|(start, _, _)| *start);
    found
}

/// Every offset the text starts at, counting matches that overlap one another.
fn occurrences(hay: &str, needle: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = hay[from..].find(needle) {
        let at = from + offset;
        found.push(at);
        from = at + hay[at..].chars().next().map_or(1, char::len_utf8);
    }
    found
}

/// The error for an `old` that sits in the file more than once.
fn elsewhere(index: usize, working: &str, found: &[(usize, usize, String)]) -> String {
    let lines: Vec<String> = found
        .iter()
        .take(MAX_LISTED)
        .map(|(at, _, _)| (1 + working[..*at].matches('\n').count()).to_string())
        .collect();
    format!(
        "edit {}: old appears {} times, on lines {}; add a line or two around it so it matches once",
        index + 1,
        found.len(),
        lines.join(", ")
    )
}

/// The hunks of a unified diff, with three lines of context and no file header.
fn describe(before: &str, after: &str) -> String {
    let changes = TextDiff::from_lines(before, after);
    let mut unified = changes.unified_diff();
    unified.context_radius(CONTEXT_LINES);
    unified.to_string().trim_end_matches('\n').to_owned()
}
