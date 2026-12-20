//! The shell tool's behaviour, on real commands in temporary directories.

use crate::support::{TempDir, assert_error, context, output};
use ez_protocol::ToolResult;
use ez_tools::{ShellTool, Tool};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tokio::time::{Instant, sleep};

#[tokio::test]
async fn both_streams_come_back_as_one_text() {
    let dir = TempDir::new("shell-streams");
    let result = ShellTool
        .run(json!({ "command": "echo out; echo err 1>&2" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("out\nerr\n")
        }
    );
}

#[tokio::test]
async fn the_command_runs_in_the_project_directory() {
    let dir = TempDir::new("shell-cwd");
    let resolved = std::fs::canonicalize(&dir.path);
    assert!(resolved.is_ok(), "cannot resolve the temporary directory");
    let result = ShellTool.run(json!({ "command": "pwd" }), &context(&dir.path)).await;
    let expected = resolved.map(|path| path.to_string_lossy().into_owned());
    assert_eq!(output(&result).trim_end(), expected.unwrap_or_default());
}

#[tokio::test]
async fn a_missing_project_directory_is_an_error_and_nothing_runs() {
    let dir = TempDir::new("shell-no-cwd");
    let marker = dir.path.join("ran.txt");
    let command = format!("touch '{}'", marker.display());
    let result = ShellTool
        .run(json!({ "command": command }), &context(&dir.path.join("gone")))
        .await;
    assert_error(&result, "cannot resolve the project directory");
    assert!(!marker.exists(), "the command ran somewhere else");
}

#[tokio::test]
async fn lines_a_command_ends_with_crlf_are_kept() {
    let dir = TempDir::new("shell-crlf");
    let result = ShellTool
        .run(json!({ "command": r"printf 'one\r\ntwo\r\n'" }), &context(&dir.path))
        .await;
    assert_eq!(output(&result), "one\ntwo\n");
}

#[tokio::test]
async fn the_environment_a_command_needs_is_set() {
    let dir = TempDir::new("shell-env");
    let result = ShellTool
        .run(
            json!({ "command": "echo $TERM $PAGER $GIT_PAGER ${PATH:+path}" }),
            &context(&dir.path),
        )
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("dumb cat cat path\n")
        }
    );
}

#[tokio::test]
async fn the_command_runs_in_a_terminal_of_fifty_rows_and_two_hundred_columns() {
    let dir = TempDir::new("shell-size");
    let result = ShellTool
        .run(json!({ "command": "stty size </dev/tty" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("50 200\n")
        }
    );
}

#[tokio::test]
async fn a_successful_command_adds_nothing_to_its_output() {
    let dir = TempDir::new("shell-success");
    let result = ShellTool.run(json!({ "command": "true" }), &context(&dir.path)).await;
    assert_eq!(result, ToolResult::Ok { output: json!("") });
}

#[tokio::test]
async fn a_failing_command_ends_with_its_exit_code() {
    let dir = TempDir::new("shell-exit-code");
    let result = ShellTool
        .run(json!({ "command": "echo before; exit 3" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("before\n[exit code 3]")
        }
    );
}

#[tokio::test]
async fn a_signal_ends_the_output_with_its_name() {
    let dir = TempDir::new("shell-signal");
    let result = ShellTool
        .run(json!({ "command": "kill -TERM $$" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("[SIGTERM]")
        }
    );
}

#[tokio::test]
async fn a_command_that_reads_input_ends_instead_of_waiting() {
    let dir = TempDir::new("shell-input");
    let result = ShellTool
        .run(json!({ "command": "read line; echo done" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("done\n")
        }
    );
}

#[tokio::test]
async fn a_timeout_keeps_the_output_so_far() {
    let dir = TempDir::new("shell-timeout");
    let result = ShellTool
        .run(
            json!({ "command": "echo before; sleep 30", "timeout_seconds": 1 }),
            &context(&dir.path),
        )
        .await;
    assert_error(&result, "timed out after 1s");
    assert_error(&result, "before");
    assert_error(&result, "pass a larger timeout_seconds");
}

#[tokio::test]
async fn a_command_that_ignores_sigterm_is_killed() {
    let dir = TempDir::new("shell-stubborn");
    let result = ShellTool
        .run(
            json!({
                "command": "trap '' TERM; echo started; while :; do sleep 0.05; done",
                "timeout_seconds": 1
            }),
            &context(&dir.path),
        )
        .await;
    assert_error(&result, "timed out after 1s");
    assert_error(&result, "started");
}

#[tokio::test]
async fn a_child_that_ignores_sigterm_dies_with_its_group() {
    let dir = TempDir::new("shell-stubborn-child");
    let result = ShellTool
        .run(
            json!({
                "command": "( trap '' TERM; sleep 30 ) & echo $! > child.txt; echo started; sleep 30",
                "timeout_seconds": 1
            }),
            &context(&dir.path),
        )
        .await;
    assert_error(&result, "timed out after 1s");
    assert_error(&result, "started");
    assert_gone(read_pid(&dir.path.join("child.txt"))).await;
}

#[tokio::test]
async fn a_cancelled_call_stops_the_command() {
    let dir = TempDir::new("shell-cancelled");
    let ctx = context(&dir.path);
    let cancel = ctx.cancel.clone();
    let call = tokio::spawn({
        let ctx = ctx.clone();
        async move {
            ShellTool
                .run(json!({ "command": "echo $$ > pid.txt; sleep 30" }), &ctx)
                .await
        }
    });
    let pid = wait_for_pid(&dir.path).await;
    cancel.cancel();
    let result = call.await;
    let stopped = matches!(&result, Ok(ToolResult::Error { message }) if message == "the call was cancelled");
    assert!(stopped, "expected the cancelled error, got {result:?}");
    assert_gone(pid).await;
}

#[tokio::test]
async fn a_dropped_call_kills_the_group() {
    let dir = TempDir::new("shell-dropped");
    let call = tokio::spawn({
        let ctx = context(&dir.path);
        async move {
            ShellTool
                .run(json!({ "command": "echo $$ > pid.txt; sleep 30" }), &ctx)
                .await
        }
    });
    let pid = wait_for_pid(&dir.path).await;
    call.abort();
    let _ = call.await;
    assert_gone(pid).await;
}

#[tokio::test]
async fn a_background_process_is_killed_with_the_command() {
    let dir = TempDir::new("shell-background");
    let result = ShellTool
        .run(
            json!({ "command": "sleep 30 & echo $! > bg.txt; echo started" }),
            &context(&dir.path),
        )
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("started\n")
        }
    );
    assert_gone(read_pid(&dir.path.join("bg.txt"))).await;
}

#[tokio::test]
async fn a_call_without_a_command_is_an_error() {
    let dir = TempDir::new("shell-no-command");
    for command in ["", "   "] {
        let result = ShellTool.run(json!({ "command": command }), &context(&dir.path)).await;
        assert_error(&result, "shell needs a command to run");
    }
}

#[tokio::test]
async fn a_timeout_out_of_range_is_an_error() {
    let dir = TempDir::new("shell-timeout-range");
    for seconds in [0, 601] {
        let result = ShellTool
            .run(
                json!({ "command": "true", "timeout_seconds": seconds }),
                &context(&dir.path),
            )
            .await;
        assert_error(&result, "timeout_seconds must be from 1 to 600");
    }
}

#[tokio::test]
async fn a_call_with_an_unknown_argument_is_an_error() {
    let dir = TempDir::new("shell-unknown");
    let result = ShellTool
        .run(json!({ "command": "true", "shell": "fish" }), &context(&dir.path))
        .await;
    assert_error(&result, "unknown field");
}

#[test]
fn the_schema_describes_the_arguments() {
    let schema = ShellTool.input_schema();
    let properties = &schema["properties"];
    for argument in ["command", "timeout_seconds"] {
        assert!(
            matches!(properties.get(argument), Some(Value::Object(_))),
            "{argument} is missing from {schema}"
        );
    }
    assert_eq!(schema["required"], json!(["command"]));
}

#[tokio::test]
async fn long_output_is_trimmed_and_saved_to_disk() {
    let dir = TempDir::new("shell-trim");
    let result = ShellTool
        .run(json!({ "command": "seq 1 2500" }), &context(&dir.path))
        .await;
    let text = output(&result);
    assert!(text.contains("1\n") && text.contains("2500\n"), "missing head or tail");
    assert!(text.contains("[output truncated: 500 lines /"), "{text}");
    let marker = "full output saved to ";
    let start = text.find(marker).map(|i| i + marker.len()).unwrap_or(0);
    let end = text[start..].find(']').map(|i| start + i).unwrap_or(start);
    let path = &text[start..end];
    let saved = std::fs::read_to_string(path).ok();
    assert!(saved.as_deref().is_some_and(|s| s.lines().count() == 2500));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o077)
            .ok();
        assert_eq!(mode, Some(0), "saved shell output must be owner-only");
    }
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn a_short_command_run_a_hundred_times_keeps_its_output() {
    let dir = TempDir::new("shell-hundred");
    let ctx = context(&dir.path);
    for _ in 0..100 {
        let result = ShellTool.run(json!({ "command": "echo ready" }), &ctx).await;
        assert_eq!(
            result,
            ToolResult::Ok {
                output: json!("ready\n")
            }
        );
    }
}

#[test]
fn commands_started_at_once_each_get_a_terminal() {
    let dir = TempDir::new("shell-burst");
    let ctx = context(&dir.path);
    let gate = std::sync::Barrier::new(8);
    let call = || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        assert!(runtime.is_ok(), "cannot start a runtime: {runtime:?}");
        gate.wait();
        let call = ShellTool.run(json!({ "command": "echo done" }), &ctx);
        runtime.ok().map(|runtime| runtime.block_on(call))
    };
    let results: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(call)).collect();
        threads.into_iter().map(|thread| thread.join().ok().flatten()).collect()
    });
    for result in results {
        assert_eq!(
            result,
            Some(ToolResult::Ok {
                output: json!("done\n")
            })
        );
    }
}

/// Waits until the command has written its process id, and returns it.
async fn wait_for_pid(dir: &Path) -> u32 {
    let file = dir.join("pid.txt");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if let Ok(pid) = text.trim().parse() {
            return pid;
        }
        assert!(Instant::now() < deadline, "no process id in {}", file.display());
        sleep(Duration::from_millis(10)).await;
    }
}

/// The process id a command wrote to a file.
fn read_pid(path: &Path) -> u32 {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let pid = text.trim().parse();
    assert!(pid.is_ok(), "no process id in {}: {text:?}", path.display());
    pid.unwrap_or(0)
}

/// Fails unless the process is gone within five seconds.
async fn assert_gone(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while alive(pid) {
        assert!(Instant::now() < deadline, "process {pid} is still running");
        sleep(Duration::from_millis(10)).await;
    }
}

/// Whether the process is still there, as `kill -0` sees it.
fn alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(true)
}
