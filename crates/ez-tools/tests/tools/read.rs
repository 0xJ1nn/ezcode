//! The read tool's behaviour, on temporary directories.

use crate::support::{TempDir, assert_error, context, output};
use ez_protocol::ToolResult;
use ez_tools::{ReadTool, Tool};
use serde_json::{Value, json};

/// The largest file the tool opens, in bytes.
const MAX_BYTES: u64 = 10 * 1024 * 1024;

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
            output: json!("2\tb\n3\tc\n2 more lines (pass offset: 4 to continue)")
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
            output: json!("4\td\n1 more line (pass offset: 5 to continue)")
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
    assert!(
        text.ends_with("2000\tline 2000\n1 more line (pass offset: 2001 to continue)\n[no trailing newline]"),
        "{text}"
    );
}

#[tokio::test]
async fn a_line_over_two_thousand_characters_is_cut() {
    let dir = TempDir::new("long-line");
    dir.file("long.txt", format!("{}\n{}\n", "x".repeat(2001), "y".repeat(2000)));
    let result = ReadTool.run(json!({ "path": "long.txt" }), &context(&dir.path)).await;
    let expected = format!(
        "1\t{}…\n2\t{}\n[1 line truncated at 2000 chars]",
        "x".repeat(1999),
        "y".repeat(2000)
    );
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

#[tokio::test]
async fn non_standard_line_endings_and_missing_final_newline_are_noted() {
    let dir = TempDir::new("endings");
    dir.file("crlf.txt", "a\r\nb\r\n");
    dir.file("mixed.txt", "a\r\nb\nc");
    let crlf = ReadTool.run(json!({ "path": "crlf.txt" }), &context(&dir.path)).await;
    assert_eq!(output(&crlf), "1\ta\n2\tb\n[CRLF line endings]");
    let mixed = ReadTool.run(json!({ "path": "mixed.txt" }), &context(&dir.path)).await;
    assert_eq!(
        output(&mixed),
        "1\ta\n2\tb\n3\tc\n[mixed CRLF/LF line endings; no trailing newline]"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn output_too_long_to_show_can_be_read_from_where_it_was_saved() {
    let dir = TempDir::new("read-output");
    let shell = ez_tools::ShellTool
        .run(json!({ "command": "seq 1 3000" }), &context(&dir.path))
        .await;
    let shown = output(&shell);
    let place = shown
        .split("full output saved to ")
        .nth(1)
        .and_then(|rest| rest.split([']', '\n']).next());
    let place = place.unwrap_or_default().to_owned();
    let read = ReadTool
        .run(json!({ "path": place, "offset": 700, "limit": 1 }), &context(&dir.path))
        .await;
    assert!(output(&read).contains("700"), "{read:?}");
    let beside = std::path::Path::new(&place).parent().and_then(|dir| dir.parent());
    let outside = beside.map(|dir| dir.join("elsewhere.txt"));
    let outside = outside.unwrap_or_default().display().to_string();
    let refused = ReadTool.run(json!({ "path": outside }), &context(&dir.path)).await;
    assert!(matches!(refused, ez_protocol::ToolResult::Error { .. }));
}

#[tokio::test]
async fn a_readable_folder_opens_and_what_is_beside_it_does_not() {
    let root = TempDir::new("read-elsewhere");
    let project = root.dir("project");
    root.file("skills/a/notes.md", "how to");
    root.file("skills-private.md", "no");
    let mut ctx = context(&project);
    ctx.readable = vec![root.path.join("skills")];
    let open = |file: &str| json!({ "path": root.path.join(file).display().to_string() });
    let inside = ReadTool.run(open("skills/a/notes.md"), &ctx).await;
    assert!(output(&inside).contains("how to"));
    let closed = {
        #[cfg(unix)]
        let mut closed = vec!["skills-private.md", "skills/../skills-private.md"];
        #[cfg(not(unix))]
        let closed = vec!["skills-private.md", "skills/../skills-private.md"];
        #[cfg(unix)]
        {
            let link = root.path.join("skills/a/link.md");
            assert!(std::os::unix::fs::symlink(root.path.join("skills-private.md"), link).is_ok());
            closed.push("skills/a/link.md");
        }
        closed
    };
    for file in closed {
        let beside = ReadTool.run(open(file), &ctx).await;
        assert!(matches!(beside, ez_protocol::ToolResult::Error { .. }), "{file}");
    }
}
