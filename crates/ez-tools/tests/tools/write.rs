//! The write tool's behaviour.

use crate::support::{TempDir, assert_error, context, output};
use ez_tools::{Tool, WriteTool};
use serde_json::json;
use std::path::Path;

/// What a file holds, or nothing when it does not exist.
fn contents(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[tokio::test]
async fn a_new_file_is_created() {
    let dir = TempDir::new("create");
    let result = WriteTool
        .run(
            json!({ "path": "notes.txt", "content": "one\ntwo\n" }),
            &context(&dir.path),
        )
        .await;
    assert_eq!(output(&result), "created notes.txt, 2 lines");
    assert_eq!(contents(&dir.path.join("notes.txt")).as_deref(), Some("one\ntwo\n"));
}

#[tokio::test]
async fn missing_directories_are_created() {
    let dir = TempDir::new("parents");
    let result = WriteTool
        .run(json!({ "path": "a/b/c.txt", "content": "deep" }), &context(&dir.path))
        .await;
    assert_eq!(output(&result), "created a/b/c.txt, 1 line");
    assert_eq!(contents(&dir.path.join("a/b/c.txt")).as_deref(), Some("deep"));
}

#[tokio::test]
async fn an_existing_file_is_replaced_whole() {
    let dir = TempDir::new("replace");
    let file = dir.file("notes.txt", "a much longer file\nthan the new one\n");
    let result = WriteTool
        .run(
            json!({ "path": "notes.txt", "content": "short\n" }),
            &context(&dir.path),
        )
        .await;
    assert_eq!(output(&result), "replaced notes.txt, 1 line");
    assert_eq!(contents(&file).as_deref(), Some("short\n"));
}

#[tokio::test]
async fn a_path_outside_the_project_is_refused() {
    let root = TempDir::new("write-escape");
    let project = root.dir("project");
    let absolute = root.path.join("absolute.txt");
    for path in ["../up.txt", "../new/up.txt", &absolute.to_string_lossy()] {
        let result = WriteTool
            .run(json!({ "path": path, "content": "x" }), &context(&project))
            .await;
        assert_error(&result, "is outside the project directory");
    }
    assert_eq!(contents(&root.path.join("up.txt")), None);
    assert!(!root.path.join("new").exists());
    assert_eq!(contents(&absolute), None);
}

#[tokio::test]
async fn a_parent_step_through_a_missing_directory_is_refused() {
    let dir = TempDir::new("missing-parent");
    let result = WriteTool
        .run(
            json!({ "path": "gone/../../up.txt", "content": "x" }),
            &context(&dir.path),
        )
        .await;
    assert_error(&result, "cannot write gone/../../up.txt");
}

#[cfg(unix)]
#[tokio::test]
async fn links_that_leave_the_project_are_refused() {
    let root = TempDir::new("write-links");
    let outside = root.dir("outside");
    let project = root.dir("project");
    for (target, link) in [(outside.clone(), "dir"), (outside.join("new.txt"), "dangling.txt")] {
        let linked = std::os::unix::fs::symlink(&target, project.join(link));
        assert!(linked.is_ok(), "cannot link {link}: {linked:?}");
    }
    let result = WriteTool
        .run(json!({ "path": "dir/new.txt", "content": "x" }), &context(&project))
        .await;
    assert_error(&result, "is outside the project directory");
    let result = WriteTool
        .run(json!({ "path": "dangling.txt", "content": "x" }), &context(&project))
        .await;
    assert_error(&result, "a link whose target does not exist");
    assert_eq!(contents(&outside.join("new.txt")), None);
}

#[tokio::test]
async fn a_directory_is_not_replaced() {
    let dir = TempDir::new("write-dir");
    dir.dir("src");
    let result = WriteTool
        .run(json!({ "path": "src", "content": "x" }), &context(&dir.path))
        .await;
    assert_error(&result, "is a directory");
}

#[tokio::test]
async fn a_file_is_not_treated_as_a_directory() {
    let dir = TempDir::new("file-parent");
    let file = dir.file("notes.txt", "text");
    let result = WriteTool
        .run(
            json!({ "path": "notes.txt/inner.txt", "content": "x" }),
            &context(&dir.path),
        )
        .await;
    assert_error(&result, "cannot write notes.txt/inner.txt");
    assert_eq!(contents(&file).as_deref(), Some("text"));
}

#[tokio::test]
async fn a_cancelled_call_writes_nothing() {
    let dir = TempDir::new("write-cancelled");
    let ctx = context(&dir.path);
    ctx.cancel.cancel();
    let result = WriteTool
        .run(json!({ "path": "a/notes.txt", "content": "x" }), &ctx)
        .await;
    assert_error(&result, "the call was cancelled");
    assert!(!dir.path.join("a").exists());
}

#[tokio::test]
async fn a_call_without_content_is_an_error() {
    let dir = TempDir::new("no-content");
    let result = WriteTool.run(json!({ "path": "notes.txt" }), &context(&dir.path)).await;
    assert_error(&result, "content");
}
