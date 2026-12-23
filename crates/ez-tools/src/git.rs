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
use tokio::process::Command;

/// Default number of commits returned by `log`.
const DEFAULT_LOG_LIMIT: usize = 20;
/// Maximum number of commits returned by `log`.
const MAX_LOG_LIMIT: usize = 100;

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
        schemars::schema_for!(GitInput).to_value()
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
    if path.is_absolute() {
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
const LOOK_ONLY: [&str; 6] = [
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
            cmd.args(fenced.args).env_clear().envs(ctx.env.iter()).envs(fenced.env);
            cmd
        }
        Some(_) | None => {
            let mut cmd = Command::new("git");
            cmd.args(all).env_clear().envs(ctx.env.iter());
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
    let output = tokio::select! {
        biased;
        () = ctx.cancel.cancelled() => return Err("the call was cancelled".to_owned()),
        result = cmd.output() => result.map_err(|error| format!("cannot run git: {error}"))?,
    };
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
