//! The git tool's behaviour, against real temporary repositories.

use crate::support::{TempDir, assert_error, context, output};
use ez_tools::{GitTool, Tool};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

fn run_cmd(dir: &Path, args: &[&str]) {
    let status = Command::new("git").args(args).current_dir(dir).status();
    assert!(status.is_ok_and(|s| s.success()), "git {args:?} failed");
}

fn init_repo(dir: &TempDir) {
    run_cmd(&dir.path, &["init", "-b", "main"]);
    run_cmd(&dir.path, &["config", "user.email", "test@example.com"]);
    run_cmd(&dir.path, &["config", "user.name", "Test User"]);
}

#[tokio::test]
async fn status_add_commit_diff_log_show_and_branch_work() {
    let dir = TempDir::new("git-flow");
    init_repo(&dir);
    dir.file("hello.txt", "one\n");

    let status = GitTool.run(json!({ "action": "status" }), &context(&dir.path)).await;
    assert!(output(&status).contains("hello.txt"), "{status:?}");

    let add = GitTool
        .run(json!({ "action": "add", "paths": ["hello.txt"] }), &context(&dir.path))
        .await;
    assert_eq!(output(&add), "");

    let commit = GitTool
        .run(
            json!({ "action": "commit", "message": "add hello" }),
            &context(&dir.path),
        )
        .await;
    assert!(output(&commit).contains("add hello"), "{commit:?}");

    dir.file("hello.txt", "one\ntwo\n");
    let diff = GitTool
        .run(
            json!({ "action": "diff", "staged": false, "path": "hello.txt" }),
            &context(&dir.path),
        )
        .await;
    assert!(output(&diff).contains("+two"), "{diff:?}");

    let log = GitTool
        .run(json!({ "action": "log", "limit": 5 }), &context(&dir.path))
        .await;
    assert!(output(&log).contains("add hello"), "{log:?}");

    let show = GitTool
        .run(json!({ "action": "show", "rev": "HEAD" }), &context(&dir.path))
        .await;
    assert!(output(&show).contains("hello.txt"), "{show:?}");

    let branch = GitTool.run(json!({ "action": "branch" }), &context(&dir.path)).await;
    assert!(output(&branch).contains("main"), "{branch:?}");
}

#[tokio::test]
async fn refuses_flag_injection_and_parent_paths() {
    let dir = TempDir::new("git-safety");
    init_repo(&dir);
    let bad_rev = GitTool
        .run(json!({ "action": "show", "rev": "--exec=true" }), &context(&dir.path))
        .await;
    assert_error(&bad_rev, "invalid git revision");

    let escape = GitTool
        .run(
            json!({ "action": "add", "paths": ["../secret.txt"] }),
            &context(&dir.path),
        )
        .await;
    assert_error(&escape, "cannot leave the project directory");

    let abs = GitTool
        .run(json!({ "action": "diff", "path": "/etc/passwd" }), &context(&dir.path))
        .await;
    assert_error(&abs, "must be relative");
}

#[test]
fn the_schema_describes_the_action_variants() {
    let schema = GitTool.input_schema();
    assert!(matches!(schema.get("oneOf"), Some(Value::Array(_))), "{schema}");
}
