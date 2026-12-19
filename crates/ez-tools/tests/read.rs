//! The read tool's behaviour, on temporary directories.

use ez_protocol::ToolResult;
use ez_tools::{Context, ReadTool, Tool};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio_util::sync::CancellationToken;

/// The largest file the tool opens, in bytes.
const MAX_BYTES: u64 = 10 * 1024 * 1024;

/// A directory in the system temp folder, removed when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ez-tools-read-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        create_dir(&path);
        Self { path }
    }

    fn file(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path.join(name);
        if let Some(parent) = path.parent() {
            create_dir(parent);
        }
        let written = std::fs::write(&path, contents);
        assert!(written.is_ok(), "cannot write {}: {written:?}", path.display());
        path
    }

    fn dir(&self, name: &str) -> PathBuf {
        let path = self.path.join(name);
        create_dir(&path);
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Creates a directory, failing the test with the path when it cannot.
fn create_dir(path: &Path) {
    let created = std::fs::create_dir_all(path);
    assert!(created.is_ok(), "cannot create {}: {created:?}", path.display());
}

/// The context a call runs in, with a token no test cancelled yet.
fn context(cwd: &Path) -> Context {
    Context {
        cwd: cwd.to_path_buf(),
        cancel: CancellationToken::new(),
    }
}

/// The text a successful result carries, or an empty string for an error.
fn output(result: &ToolResult) -> &str {
    match result {
        ToolResult::Ok { output } => output.as_str().unwrap_or_default(),
        ToolResult::Error { .. } => "",
    }
}

/// Fails unless the result is an error naming what went wrong.
fn assert_error(result: &ToolResult, expected: &str) {
    assert!(
        matches!(result, ToolResult::Error { message } if message.contains(expected)),
        "expected an error naming {expected}, got {result:?}"
    );
}

#[tokio::test]
async fn reads_every_line_with_its_number() {
    let dir = TempDir::new("lines");
    dir.file("notes.txt", "first\nsecond\nthird\n");
    let result = ReadTool.run(json!({ "path": "notes.txt" }), &context(&dir.path)).await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("1\tfirst\n2\tsecond\n3\tthird")
        }
    );
}

#[tokio::test]
async fn offset_and_limit_select_a_window() {
    let dir = TempDir::new("window");
    dir.file("five.txt", "a\nb\nc\nd\ne\n");
    let result = ReadTool
        .run(
            json!({ "path": "five.txt", "offset": 2, "limit": 2 }),
            &context(&dir.path),
        )
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("2\tb\n3\tc\n2 more lines")
        }
    );
    let result = ReadTool
        .run(
            json!({ "path": "five.txt", "offset": 4, "limit": 1 }),
            &context(&dir.path),
        )
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("4\td\n1 more line")
        }
    );
}

#[tokio::test]
async fn the_default_limit_is_two_thousand_lines() {
    let dir = TempDir::new("limit");
    let body = (1..=2001)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    dir.file("long.txt", body);
    let result = ReadTool.run(json!({ "path": "long.txt" }), &context(&dir.path)).await;
    let text = output(&result);
    assert!(text.starts_with("1\tline 1\n2\tline 2\n"), "{text}");
    assert!(text.ends_with("2000\tline 2000\n1 more line"), "{text}");
}

#[tokio::test]
async fn a_line_over_two_thousand_characters_is_cut() {
    let dir = TempDir::new("long-line");
    dir.file("long.txt", format!("{}\n{}\n", "x".repeat(2001), "y".repeat(2000)));
    let result = ReadTool.run(json!({ "path": "long.txt" }), &context(&dir.path)).await;
    let expected = format!("1\t{}…\n2\t{}", "x".repeat(1999), "y".repeat(2000));
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!(expected)
        }
    );
}

#[tokio::test]
async fn a_parent_escape_is_refused() {
    let root = TempDir::new("parent-escape");
    root.file("secret.txt", "outside");
    let project = root.dir("project");
    let result = ReadTool
        .run(json!({ "path": "../secret.txt" }), &context(&project))
        .await;
    assert_error(&result, "is outside the project directory");
}

#[tokio::test]
async fn an_absolute_escape_is_refused() {
    let root = TempDir::new("absolute-escape");
    let secret = root.file("secret.txt", "outside");
    let project = root.dir("project");
    let result = ReadTool
        .run(json!({ "path": secret.to_string_lossy() }), &context(&project))
        .await;
    assert_error(&result, "is outside the project directory");
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_escape_is_refused() {
    let root = TempDir::new("symlink-escape");
    let secret = root.file("secret.txt", "outside");
    let project = root.dir("project");
    let link = project.join("link.txt");
    let linked = std::os::unix::fs::symlink(&secret, &link);
    assert!(linked.is_ok(), "cannot link {}: {linked:?}", link.display());
    let result = ReadTool.run(json!({ "path": "link.txt" }), &context(&project)).await;
    assert_error(&result, "is outside the project directory");
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_inside_the_project_is_followed() {
    let root = TempDir::new("symlink-inside");
    let project = root.dir("project");
    let notes = project.join("notes.txt");
    root.file("project/notes.txt", "linked\n");
    let link = project.join("link.txt");
    let linked = std::os::unix::fs::symlink(&notes, &link);
    assert!(linked.is_ok(), "cannot link {}: {linked:?}", link.display());
    let result = ReadTool.run(json!({ "path": "link.txt" }), &context(&project)).await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("1\tlinked")
        }
    );
}

#[tokio::test]
async fn a_missing_file_is_an_error() {
    let dir = TempDir::new("missing");
    let result = ReadTool.run(json!({ "path": "gone.txt" }), &context(&dir.path)).await;
    assert_error(&result, "cannot read gone.txt");
}

#[tokio::test]
async fn a_directory_is_an_error() {
    let dir = TempDir::new("directory");
    dir.file("src/main.rs", "fn main() {}\n");
    let result = ReadTool.run(json!({ "path": "src" }), &context(&dir.path)).await;
    assert_error(&result, "is a directory");
}

#[tokio::test]
async fn a_binary_file_is_an_error() {
    let dir = TempDir::new("binary");
    dir.file("image.png", [0x89, b'P', b'N', b'G', 0, 1, 2]);
    let result = ReadTool.run(json!({ "path": "image.png" }), &context(&dir.path)).await;
    assert_error(&result, "is a binary file");
}

#[tokio::test]
async fn a_nul_past_the_first_eight_kilobytes_is_text() {
    let dir = TempDir::new("late-nul");
    let mut bytes = vec![b'a'; 8 * 1024];
    bytes.extend_from_slice(b"\0text");
    dir.file("late.txt", bytes);
    let result = ReadTool.run(json!({ "path": "late.txt" }), &context(&dir.path)).await;
    assert!(matches!(result, ToolResult::Ok { .. }), "expected text, got {result:?}");
}

#[tokio::test]
async fn a_file_over_ten_megabytes_is_an_error() {
    let dir = TempDir::new("large");
    let path = dir.path.join("large.txt");
    let sized = std::fs::File::create(&path).and_then(|file| file.set_len(MAX_BYTES + 1));
    assert!(sized.is_ok(), "cannot size {}: {sized:?}", path.display());
    let result = ReadTool.run(json!({ "path": "large.txt" }), &context(&dir.path)).await;
    assert_error(&result, "stops at 10 MB");
}

#[tokio::test]
async fn a_cancelled_call_is_an_error() {
    let dir = TempDir::new("cancelled");
    dir.file("notes.txt", "text\n");
    let ctx = context(&dir.path);
    ctx.cancel.cancel();
    let result = ReadTool.run(json!({ "path": "notes.txt" }), &ctx).await;
    assert_error(&result, "the call was cancelled");
}

#[tokio::test]
async fn a_call_without_a_path_is_an_error() {
    let dir = TempDir::new("no-path");
    let result = ReadTool.run(json!({ "offset": 2 }), &context(&dir.path)).await;
    assert_error(&result, "path");
}

#[tokio::test]
async fn a_call_with_an_unknown_argument_is_an_error() {
    let dir = TempDir::new("unknown");
    dir.file("notes.txt", "text\n");
    let result = ReadTool
        .run(json!({ "path": "notes.txt", "depth": 2 }), &context(&dir.path))
        .await;
    assert_error(&result, "unknown field");
}

#[test]
fn the_schema_describes_the_arguments() {
    let schema = ReadTool.input_schema();
    let properties = &schema["properties"];
    for argument in ["path", "offset", "limit"] {
        assert!(
            matches!(properties.get(argument), Some(Value::Object(_))),
            "{argument} is missing from {schema}"
        );
    }
    assert_eq!(schema["required"], json!(["path"]));
}
