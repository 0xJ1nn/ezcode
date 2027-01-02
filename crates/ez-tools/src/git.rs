//! The git tool: structured read and commit operations without invoking a shell.

use crate::project;
use crate::shell_output;
use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Component, Path};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// Default number of commits returned by `log`.
const DEFAULT_LOG_LIMIT: usize = 20;
/// Maximum number of commits returned by `log`.
const MAX_LOG_LIMIT: usize = 100;
/// The longest git may take to look at a repository. A commit has no limit, since it runs the project's hooks.
const LOOK_LIMIT: Duration = Duration::from_secs(120);

/// One structured git operation the model may request.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum GitInput {
    /// Shows short status with branch and ahead/behind counts.
    Status,
    /// Shows unstaged or staged diffs, optionally narrowed to one relative path.
    Diff {
        /// When true, inspects the staging area (`--cached`).
        #[serde(default)]
        staged: bool,
        /// Optional relative path inside the project.
        path: Option<String>,
    },
    /// Shows recent commits in compact oneline form.
    Log {
        /// Maximum commits to show (1..=100, default 20).
        limit: Option<usize>,
        /// Optional relative path inside the project.
        path: Option<String>,
    },
    /// Shows one commit or object reference.
    Show {
        /// Commit hash, branch, tag, or revision expression not starting with `-`.
        rev: String,
    },
    /// Lists local branches and marks the active branch.
    Branch,
    /// Stages explicit project-relative paths.
    Add {
        /// Files or directories inside the project to stage.
        paths: Vec<String>,
    },
    /// Creates a commit from the currently staged changes.
    Commit {
        /// Commit message written with `-m`.
        message: String,
    },
}

/// Runs structured git operations inside the project directory.
#[derive(Debug, Default, Clone, Copy)]
pub struct GitTool;

impl Tool for GitTool {
    fn name(&self) -> &'static str {
        "git"
    }

    fn description(&self) -> &'static str {
        "Run structured git operations (status, diff, log, show, branch, add, commit) in the project."
    }

    fn input_schema(&self) -> Value {
        crate::tool::input_schema::<GitInput>()
    }

    fn parallel_safe(&self, input: &Value) -> bool {
        matches!(
            input.get("action").and_then(Value::as_str),
            Some("status" | "diff" | "log" | "show" | "branch")
        )
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(git(input, ctx).await)
    }
}

async fn git(input: Value, ctx: &Context) -> Result<String, String> {
    let parsed: GitInput = serde_json::from_value(input).map_err(|error| format!("invalid git arguments: {error}"))?;
    project::check_cancelled(ctx)?;
    let root = project::root(ctx).await?;
    let reads = !matches!(parsed, GitInput::Add { .. } | GitInput::Commit { .. });
    let args = build_args(parsed)?;
    run_git(&root, reads, &args, ctx).await
}

fn build_args(input: GitInput) -> Result<Vec<String>, String> {
    match input {
        GitInput::Status => Ok(vec!["status".into(), "-sb".into()]),
        GitInput::Diff { staged, path } => {
            let mut args = vec!["diff".into(), "--no-ext-diff".into(), "--no-textconv".into()];
            if staged {
                args.push("--cached".into());
            }
            if let Some(rel) = path {
                validate_rel_path(&rel)?;
                args.push("--".into());
                args.push(rel);
            }
            Ok(args)
        }
        GitInput::Log { limit, path } => {
            let count = limit.unwrap_or(DEFAULT_LOG_LIMIT);
            if !(1..=MAX_LOG_LIMIT).contains(&count) {
                return Err(format!("limit must be from 1 to {MAX_LOG_LIMIT}, not {count}"));
            }
            let mut args = vec!["log".into(), "--oneline".into(), "-n".into(), count.to_string()];
            if let Some(rel) = path {
                validate_rel_path(&rel)?;
                args.push("--".into());
                args.push(rel);
            }
            Ok(args)
        }
        GitInput::Show { rev } => {
            validate_rev(&rev)?;
            Ok(vec![
                "show".into(),
                "--no-ext-diff".into(),
                "--no-textconv".into(),
                "--stat".into(),
                "--patch".into(),
                rev,
            ])
        }
        GitInput::Branch => Ok(vec!["branch".into(), "--list".into()]),
        GitInput::Add { paths } => {
            if paths.is_empty() {
                return Err("git add needs at least one path".to_owned());
            }
            let mut args = vec!["add".into(), "--".into()];
            for rel in paths {
                validate_rel_path(&rel)?;
                args.push(rel);
            }
            Ok(args)
        }
        GitInput::Commit { message } => {
            if message.trim().is_empty() {
                return Err("git commit needs a non-empty message".to_owned());
            }
            Ok(vec!["commit".into(), "-m".into(), message])
        }
    }
}

fn validate_rel_path(raw: &str) -> Result<(), String> {
    if raw.is_empty() || raw.starts_with('-') {
        return Err(format!("invalid path argument: {raw}"));
    }
    let path = Path::new(raw);
    if matches!(
        path.components().next(),
        Some(std::path::Component::Prefix(_) | std::path::Component::RootDir)
    ) || path.is_absolute()
    {
        return Err(format!("{raw} must be relative to the project directory"));
    }
    if path.components().any(|comp| matches!(comp, Component::ParentDir)) {
        return Err(format!("{raw} cannot leave the project directory"));
    }
    Ok(())
}

fn validate_rev(rev: &str) -> Result<(), String> {
    if rev.trim().is_empty() || rev.starts_with('-') {
        return Err(format!("invalid git revision: {rev}"));
    }
    Ok(())
}

/// Settings that keep a repository's own config from starting programs when it is only looked at.
pub(crate) const LOOK_ONLY: [&str; 6] = [
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "log.showSignature=false",
];

async fn run_git(root: &Path, reads: bool, args: &[String], ctx: &Context) -> Result<String, String> {
    // A folder of the project that is itself a bare repository brings its own config.
    let mut all = vec!["-c".to_owned(), "safe.bareRepository=explicit".to_owned()];
    if reads {
        all.extend(LOOK_ONLY.map(str::to_owned));
    }
    all.extend(args.iter().cloned());
    let mut cmd = match &ctx.fence {
        // A commit runs the project's hooks.
        Some(fence) if !reads => {
            let fenced = fence.wrap("git", &all).ok_or("there is no sandbox on this system")?;
            let mut cmd = Command::new(fenced.program);
            cmd.args(fenced.args)
                .env_clear()
                .envs(ctx.env.for_command())
                .envs(fenced.env);
            cmd
        }
        Some(_) | None => {
            let mut cmd = Command::new("git");
            cmd.args(all).env_clear().envs(ctx.env.for_command());
            cmd
        }
    };
    if reads {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .env("GIT_PAGER", "cat")
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true);
    let output = run_command(&mut cmd, &ctx.cancel, reads.then_some(LOOK_LIMIT)).await?;
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    let trimmed = shell_output::trim_for_model(combined).await;
    if !output.status.success() {
        let code = output
            .status
            .code()
            .map_or_else(|| "signal".to_owned(), |value| value.to_string());
        if trimmed.is_empty() {
            return Err(format!("git failed with exit status {code}"));
        }
        return Err(format!("{}\n[exit code {code}]", trimmed.trim_end()));
    }
    Ok(trimmed)
}

/// Everything a pipe of git gives until it closes.
#[cfg(unix)]
async fn read_all(pipe: Option<impl tokio::io::AsyncRead + Unpin>) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut bytes).await?;
    }
    Ok(bytes)
}

/// Says that git took too long once `limit` has passed. Without a limit it never does.
async fn out_of_time(limit: Option<Duration>) -> String {
    let Some(limit) = limit else {
        return std::future::pending().await;
    };
    tokio::time::sleep(limit).await;
    format!("git took longer than {} seconds and was stopped", limit.as_secs())
}

/// Runs git in a process group of its own and ends the group when the call does.
async fn run_command(
    cmd: &mut Command,
    cancel: &tokio_util::sync::CancellationToken,
    limit: Option<Duration>,
) -> Result<std::process::Output, String> {
    #[cfg(unix)]
    {
        use crate::process_group::{Group, KILL_GRACE, exited, terminate};
        use rustix::process::{Pid, Signal};
        use std::process::Stdio;
        if cancel.is_cancelled() {
            return Err("the call was cancelled".to_owned());
        }
        cmd.process_group(0);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|error| format!("cannot run git: {error}"))?;
        let leader = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(Pid::from_raw)
            .ok_or_else(|| "cannot run git: it has no process id".to_owned())?;
        let group = Group::new(leader);
        let (out, err) = (child.stdout.take(), child.stderr.take());
        // Git is reaped only at the end: until then no other group can have its id.
        let output = async {
            let output = tokio::try_join!(read_all(out), read_all(err));
            let _ = exited(leader).await;
            output
        };
        let read = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                terminate(&group, &mut exited(leader)).await;
                group.signal(Signal::KILL);
                Err("the call was cancelled".to_owned())
            }
            message = out_of_time(limit) => {
                terminate(&group, &mut exited(leader)).await;
                group.signal(Signal::KILL);
                Err(message)
            }
            read = output => read.map_err(|error| format!("cannot run git: {error}")),
        };
        // Git may leave its own housekeeping running after a commit, and that has to finish.
        group.release();
        let status = tokio::time::timeout(KILL_GRACE, child.wait()).await;
        let (stdout, stderr) = read?;
        let status = status
            .map_err(std::io::Error::from)
            .flatten()
            .map_err(|error| format!("cannot run git: {error}"))?;
        Ok(std::process::Output { status, stdout, stderr })
    }
    #[cfg(windows)]
    {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = cmd.spawn().map_err(|error| format!("cannot run git: {error}"))?;
        let pid = child.id();
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                crate::win_tree::kill_tree(pid).await;
                Err("the call was cancelled".to_owned())
            }
            message = out_of_time(limit) => {
                crate::win_tree::kill_tree(pid).await;
                Err(message)
            }
            result = child.wait_with_output() => result
                .map_err(|error| format!("cannot run git: {error}")),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let output = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err("the call was cancelled".to_owned()),
            message = out_of_time(limit) => return Err(message),
            result = cmd.output() => result.map_err(|error| format!("cannot run git: {error}"))?,
        };
        Ok(output)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::run_command;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    use tokio::process::Command;

    #[tokio::test]
    async fn a_git_command_that_runs_too_long_is_stopped() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let cancel = tokio_util::sync::CancellationToken::new();
        let started = Instant::now();
        let error = match run_command(&mut cmd, &cancel, Some(Duration::from_millis(50))).await {
            Ok(_) => "the slow command was not stopped".to_owned(),
            Err(error) => error,
        };
        assert!(error.contains("took longer than"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
