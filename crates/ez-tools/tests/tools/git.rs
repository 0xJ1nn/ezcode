//! The git tool's behaviour, against real temporary repositories.

use crate::support::{TempDir, assert_error, context, output};
use ez_tools::{GitTool, Tool};
use serde_json::json;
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
    assert_eq!(schema["type"], "object", "{schema}");
    assert!(schema.get("oneOf").is_none(), "{schema}");
    assert_eq!(
        schema["properties"]["action"]["enum"],
        json!(["status", "diff", "log", "show", "branch", "add", "commit"]),
        "{schema}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn looking_at_a_repository_starts_none_of_its_programs() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("git-programs");
    init_repo(&dir);
    dir.file("a.txt", "one\n");
    run_cmd(&dir.path, &["add", "a.txt"]);
    run_cmd(&dir.path, &["commit", "-m", "first"]);
    let mark = dir.path.join(".git/ran");
    let script = dir.file(".git/program", format!("#!/bin/sh\ntouch '{}'\n", mark.display()));
    let hook = dir.file(
        ".git/hooks/post-index-change",
        format!("#!/bin/sh\ntouch '{}'\n", mark.display()),
    );
    for file in [&script, &hook] {
        let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755));
    }
    let program = script.display().to_string();
    for key in ["core.fsmonitor", "diff.external", "gpg.program", "core.pager"] {
        run_cmd(&dir.path, &["config", key, &program]);
    }
    run_cmd(&dir.path, &["config", "log.showSignature", "true"]);
    let _ = std::fs::remove_file(&mark);
    dir.file("a.txt", "two\n");
    for input in [
        json!({ "action": "status" }),
        json!({ "action": "diff" }),
        json!({ "action": "log" }),
        json!({ "action": "show", "rev": "HEAD" }),
        json!({ "action": "branch" }),
    ] {
        let result = GitTool.run(input.clone(), &context(&dir.path)).await;
        assert!(matches!(result, ez_protocol::ToolResult::Ok { .. }), "{result:?}");
        assert!(!mark.exists(), "{input} started a program");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn cancelling_a_commit_ends_its_hooks_and_their_children() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("git-cancel-group");
    init_repo(&dir);
    dir.file("a.txt", "one\n");
    run_cmd(&dir.path, &["add", "a.txt"]);
    let grandchild = dir.path.join("grandchild.txt");
    let hook = dir.file(
        ".git/hooks/pre-commit",
        format!("#!/bin/sh\nsleep 30 &\necho $! > '{}'\nwait\n", grandchild.display()),
    );
    let _ = std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755));

    let ctx = context(&dir.path);
    let cancel = ctx.cancel.clone();
    let call = tokio::spawn({
        let ctx = ctx.clone();
        async move {
            GitTool
                .run(json!({ "action": "commit", "message": "cancelled" }), &ctx)
                .await
        }
    });
    let pid = wait_for_pid(&grandchild).await;
    cancel.cancel();
    let result = call.await;
    assert!(
        matches!(result, Ok(ez_protocol::ToolResult::Error { ref message }) if message == "the call was cancelled"),
        "{result:?}"
    );
    await_gone(pid).await;
}

/// The clock stands still and jumps to the next limit as soon as everything waits, so a limit on the hook would end it.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_commit_waits_for_slow_hooks() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("git-slow-hook");
    init_repo(&dir);
    dir.file("a.txt", "one\n");
    run_cmd(&dir.path, &["add", "a.txt"]);
    let hook = dir.file(".git/hooks/pre-commit", "#!/bin/sh\nsleep 1\n");
    let _ = std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755));
    let result = GitTool
        .run(
            json!({ "action": "commit", "message": "slow hook" }),
            &context(&dir.path),
        )
        .await;
    assert!(matches!(result, ez_protocol::ToolResult::Ok { .. }), "{result:?}");
}

#[cfg(unix)]
async fn wait_for_pid(path: &Path) -> u32 {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(text) = tokio::fs::read_to_string(path).await
            && let Ok(pid) = text.trim().parse::<u32>()
        {
            return pid;
        }
        assert!(Instant::now() < deadline, "no process id in {}", path.display());
        tokio::task::yield_now().await;
    }
}

#[cfg(unix)]
async fn await_gone(pid: u32) {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = tokio::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .await;
        // One that nobody has reaped yet is gone as well.
        let gone = |state: String| state.trim().is_empty() || state.starts_with('Z');
        if state.is_ok_and(|state| gone(String::from_utf8_lossy(&state.stdout).into_owned())) {
            return;
        }
        assert!(Instant::now() < deadline, "process {pid} is still running");
        tokio::task::yield_now().await;
    }
}
