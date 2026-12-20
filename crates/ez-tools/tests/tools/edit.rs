//! The edit tool's behaviour, on temporary directories.

use crate::support::{TempDir, assert_error, context, output};
use ez_protocol::ToolResult;
use ez_tools::{EditTool, Tool};
use serde_json::{Value, json};
use std::path::Path;

/// Runs one call against a temporary directory.
async fn run(dir: &TempDir, input: Value) -> ToolResult {
    EditTool.run(input, &context(&dir.path)).await
}

/// What a file holds, so a refused edit is shown to have changed nothing.
fn contents(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[tokio::test]
async fn one_replacement_returns_the_hunk_that_shows_it() {
    let dir = TempDir::new("edit-one");
    let file = dir.file("notes.txt", "one\ntwo\nthree\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "two", "new": "TWO" }] }),
    )
    .await;
    assert_eq!(output(&result), "@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three");
    assert_eq!(contents(&file).as_deref(), Some("one\nTWO\nthree\n"));
}

#[tokio::test]
async fn a_hunk_shows_three_lines_of_context_and_the_rest_split_off() {
    let dir = TempDir::new("edit-context");
    let body = (1..=20).map(|line| format!("l{line}\n")).collect::<String>();
    let file = dir.file("long.txt", &body);
    let result = run(
        &dir,
        json!({
            "path": "long.txt",
            "edits": [{ "old": "l3\n", "new": "L3\n" }, { "old": "l17\n", "new": "L17\n" }],
        }),
    )
    .await;
    assert_eq!(
        output(&result),
        "@@ -1,6 +1,6 @@\n l1\n l2\n-l3\n+L3\n l4\n l5\n l6\n\
         @@ -14,7 +14,7 @@\n l14\n l15\n l16\n-l17\n+L17\n l18\n l19\n l20"
    );
    assert!(contents(&file).is_some_and(|text| text.contains("L3\n") && text.contains("L17\n")));
}

#[tokio::test]
async fn edits_are_matched_against_the_file_before_the_call() {
    let dir = TempDir::new("edit-original");
    let file = dir.file("notes.txt", "one\ntwo\n");
    let result = run(
        &dir,
        json!({
            "path": "notes.txt",
            "edits": [{ "old": "one", "new": "two" }, { "old": "two", "new": "three" }],
        }),
    )
    .await;
    assert!(matches!(result, ToolResult::Ok { .. }), "{result:?}");
    assert_eq!(contents(&file).as_deref(), Some("two\nthree\n"));
}

#[tokio::test]
async fn a_crlf_file_keeps_its_line_endings() {
    let dir = TempDir::new("edit-crlf");
    let file = dir.file("notes.txt", "one\r\ntwo\r\nthree\r\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "two\nthree", "new": "2\n3" }] }),
    )
    .await;
    assert!(
        matches!(result, ToolResult::Ok { .. }),
        "expected a change, got {result:?}"
    );
    assert_eq!(
        contents(&file).as_deref(),
        Some("one\r\n2\r\n3\r\n"),
        "carriage returns were lost"
    );
}

#[tokio::test]
async fn a_mixed_file_is_matched_as_it_is_until_the_crlf_form_matches() {
    let dir = TempDir::new("edit-mixed");
    let plain = dir.file("plain.txt", "keep\r\nplain\n");
    let result = run(
        &dir,
        json!({ "path": "plain.txt", "edits": [{ "old": "plain", "new": "PLAIN" }] }),
    )
    .await;
    assert!(matches!(result, ToolResult::Ok { .. }), "{result:?}");
    assert_eq!(contents(&plain).as_deref(), Some("keep\r\nPLAIN\n"));
    let crlf = dir.file("crlf.txt", "a\r\nb\nc\n");
    let result = run(
        &dir,
        json!({ "path": "crlf.txt", "edits": [{ "old": "a\nb", "new": "A\nB" }] }),
    )
    .await;
    assert!(matches!(result, ToolResult::Ok { .. }), "{result:?}");
    assert_eq!(contents(&crlf).as_deref(), Some("A\r\nB\nc\n"));
}

#[tokio::test]
async fn carriage_returns_in_the_call_are_not_doubled() {
    let dir = TempDir::new("edit-sent-crlf");
    let file = dir.file("notes.txt", "one\r\ntwo\r\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "one\r\ntwo", "new": "1\r\n2" }] }),
    )
    .await;
    assert!(matches!(result, ToolResult::Ok { .. }), "{result:?}");
    assert_eq!(contents(&file).as_deref(), Some("1\r\n2\r\n"));
}

#[tokio::test]
async fn a_match_in_either_line_ending_counts_in_a_mixed_file() {
    let dir = TempDir::new("edit-mixed-twice");
    let file = dir.file("notes.txt", "a\r\nb\r\na\nb\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "a\nb", "new": "x" }] }),
    )
    .await;
    assert_error(&result, "edit 1: old appears 2 times, on lines 1, 3");
    assert_eq!(contents(&file).as_deref(), Some("a\r\nb\r\na\nb\n"));
}

#[tokio::test]
async fn a_byte_order_mark_is_kept() {
    let dir = TempDir::new("edit-bom");
    let file = dir.file("notes.txt", "\u{feff}one\ntwo\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "two", "new": "TWO" }] }),
    )
    .await;
    assert_eq!(output(&result), "@@ -1,2 +1,2 @@\n one\n-two\n+TWO");
    assert_eq!(contents(&file).as_deref(), Some("\u{feff}one\nTWO\n"));
}

#[tokio::test]
async fn a_missing_final_line_feed_is_kept() {
    let dir = TempDir::new("edit-no-final-feed");
    let file = dir.file("notes.txt", "one\ntwo");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "two", "new": "TWO" }] }),
    )
    .await;
    assert_eq!(
        output(&result),
        "@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+TWO\n\\ No newline at end of file"
    );
    assert_eq!(contents(&file).as_deref(), Some("one\nTWO"));
}

#[tokio::test]
async fn a_call_without_edits_is_an_error() {
    let dir = TempDir::new("edit-none");
    let file = dir.file("notes.txt", "text\n");
    let result = run(&dir, json!({ "path": "notes.txt", "edits": [] })).await;
    assert_error(&result, "at least one edit");
    assert_eq!(contents(&file).as_deref(), Some("text\n"));
}

#[tokio::test]
async fn an_empty_old_is_an_error() {
    let dir = TempDir::new("edit-empty-old");
    let file = dir.file("notes.txt", "text\n");
    let result = run(
        &dir,
        json!({
            "path": "notes.txt",
            "edits": [{ "old": "text", "new": "TEXT" }, { "old": "", "new": "x" }],
        }),
    )
    .await;
    assert_error(&result, "edit 2: old is empty");
    assert_eq!(contents(&file).as_deref(), Some("text\n"));
}

#[tokio::test]
async fn an_old_equal_to_new_is_an_error() {
    let dir = TempDir::new("edit-same");
    let file = dir.file("notes.txt", "text\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "text", "new": "text" }] }),
    )
    .await;
    assert_error(&result, "edit 1: old and new are the same");
    assert_eq!(contents(&file).as_deref(), Some("text\n"));
}

#[tokio::test]
async fn an_old_that_is_missing_says_to_read_the_file_again() {
    let dir = TempDir::new("edit-missing");
    let file = dir.file("notes.txt", "text\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "gone\n", "new": "x" }] }),
    )
    .await;
    assert_error(&result, "edit 1: old was not found in the file");
    assert_error(&result, "read the file again and copy the text without line numbers");
    assert_eq!(contents(&file).as_deref(), Some("text\n"));
}

#[tokio::test]
async fn an_old_found_twice_names_its_lines() {
    let dir = TempDir::new("edit-twice");
    let file = dir.file("notes.txt", "same\nother\nsame\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "same", "new": "x" }] }),
    )
    .await;
    assert_error(&result, "edit 1: old appears 2 times, on lines 1, 3");
    assert_eq!(contents(&file).as_deref(), Some("same\nother\nsame\n"));
}

#[tokio::test]
async fn no_more_than_five_lines_are_listed() {
    let dir = TempDir::new("edit-many");
    let body = (1..=11)
        .map(|line| if line % 2 == 1 { "same\n" } else { "other\n" })
        .collect::<String>();
    let file = dir.file("notes.txt", &body);
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "same", "new": "x" }] }),
    )
    .await;
    assert_error(&result, "appears 6 times, on lines 1, 3, 5, 7, 9;");
    assert_eq!(contents(&file).as_deref(), Some(body.as_str()));
}

#[tokio::test]
async fn matches_that_overlap_one_another_count_as_two() {
    let dir = TempDir::new("edit-overlapping-matches");
    let file = dir.file("notes.txt", "aaa\n");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "aa", "new": "x" }] }),
    )
    .await;
    assert_error(&result, "old appears 2 times, on lines 1, 1");
    assert_eq!(contents(&file).as_deref(), Some("aaa\n"));
}

#[tokio::test]
async fn two_edits_that_overlap_are_refused() {
    let dir = TempDir::new("edit-overlap");
    let file = dir.file("notes.txt", "abcd\n");
    let result = run(
        &dir,
        json!({
            "path": "notes.txt",
            "edits": [{ "old": "abc", "new": "x" }, { "old": "bcd", "new": "y" }],
        }),
    )
    .await;
    assert_error(&result, "edits 1 and 2 overlap");
    assert_eq!(contents(&file).as_deref(), Some("abcd\n"));
}

#[tokio::test]
async fn one_failing_edit_writes_nothing() {
    let dir = TempDir::new("edit-all-or-nothing");
    let file = dir.file("notes.txt", "one\ntwo\n");
    let result = run(
        &dir,
        json!({
            "path": "notes.txt",
            "edits": [{ "old": "one", "new": "ONE" }, { "old": "gone", "new": "x" }],
        }),
    )
    .await;
    assert_error(&result, "edit 2: old was not found");
    assert_eq!(contents(&file).as_deref(), Some("one\ntwo\n"));
}

#[tokio::test]
async fn a_file_that_is_not_utf8_is_refused() {
    let dir = TempDir::new("edit-utf8");
    let bytes = vec![b'a', 0x80, b'\n'];
    dir.file("bad.txt", &bytes);
    let result = run(
        &dir,
        json!({ "path": "bad.txt", "edits": [{ "old": "a", "new": "b" }] }),
    )
    .await;
    assert_error(&result, "bad.txt is not valid UTF-8; editing it would damage it");
    assert_eq!(
        std::fs::read(dir.path.join("bad.txt")).ok().as_deref(),
        Some(bytes.as_slice())
    );
}

#[tokio::test]
async fn a_cancelled_call_writes_nothing() {
    let dir = TempDir::new("edit-cancelled");
    let file = dir.file("notes.txt", "text\n");
    let ctx = context(&dir.path);
    ctx.cancel.cancel();
    let result = EditTool
        .run(
            json!({ "path": "notes.txt", "edits": [{ "old": "text", "new": "x" }] }),
            &ctx,
        )
        .await;
    assert_error(&result, "the call was cancelled");
    assert_eq!(contents(&file).as_deref(), Some("text\n"));
}

#[tokio::test]
async fn a_path_outside_the_project_is_refused() {
    let root = TempDir::new("edit-escape");
    let secret = root.file("secret.txt", "outside\n");
    let project = root.dir("project");
    let result = EditTool
        .run(
            json!({ "path": "../secret.txt", "edits": [{ "old": "outside", "new": "x" }] }),
            &context(&project),
        )
        .await;
    assert_error(&result, "is outside the project directory");
    assert_eq!(contents(&secret).as_deref(), Some("outside\n"));
}

#[tokio::test]
async fn a_binary_file_is_refused() {
    let dir = TempDir::new("edit-binary");
    dir.file("image.png", [0x89, b'P', b'N', b'G', 0, 1, 2]);
    let result = run(
        &dir,
        json!({ "path": "image.png", "edits": [{ "old": "PNG", "new": "x" }] }),
    )
    .await;
    assert_error(&result, "image.png is a binary file");
}

#[tokio::test]
async fn unknown_arguments_are_refused() {
    let dir = TempDir::new("edit-unknown");
    let file = dir.file("notes.txt", "text\n");
    let result = run(
        &dir,
        json!({
            "path": "notes.txt",
            "edits": [{ "old": "text", "new": "x", "line": 1 }],
        }),
    )
    .await;
    assert_error(&result, "unknown field");
    let result = run(
        &dir,
        json!({ "path": "notes.txt", "edits": [{ "old": "text", "new": "x" }], "count": 1 }),
    )
    .await;
    assert_error(&result, "unknown field");
    assert_eq!(contents(&file).as_deref(), Some("text\n"));
}

#[test]
fn the_schema_describes_the_arguments() {
    let schema = EditTool.input_schema();
    let properties = &schema["properties"];
    for argument in ["path", "edits"] {
        assert!(
            matches!(properties.get(argument), Some(Value::Object(_))),
            "{argument} is missing from {schema}"
        );
    }
    assert_eq!(schema["required"], json!(["path", "edits"]));
}
