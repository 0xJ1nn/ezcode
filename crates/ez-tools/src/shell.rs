//! The shell tool: one command in a real terminal, inside the project directory.

use crate::command_run::{Job, run};
use crate::project;
use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use ez_sandbox::{AskSite, Fence, Proxy};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::future::Future;
use std::io;
use std::time::Duration;

/// The timeout a command gets when the call names none, in seconds.
const DEFAULT_TIMEOUT_SECONDS: u64 = 120;
/// The longest timeout a call may ask for, in seconds.
const MAX_TIMEOUT_SECONDS: u64 = 600;

/// The arguments a model sends to `shell`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ShellInput {
    /// The command line to run, as the shell would take it.
    command: String,
    /// How many seconds the command may run, from 1 to 600; 120 by default.
    timeout_seconds: Option<u64>,
    /// Commands may run in a sandbox: they write only to the project and to temporary folders, cannot read keys,
    /// and reach sites only through HTTP and HTTPS, each after a yes. Leave this out first. If the command cannot work there, send it again with the
    /// reason here, in one short sentence the user can judge.
    #[expect(dead_code, reason = "the rules decide on it before the call gets here")]
    outside: Option<String>,
}

/// Runs one command in the project, in a terminal, ending it and whatever it started.
#[derive(Debug, Default, Clone, Copy)]
pub struct ShellTool;

impl Tool for ShellTool {
    fn name(&self) -> &'static str {
        "shell"
    }

    fn description(&self) -> &'static str {
        "Run a command in the project directory and return what it printed, both streams together."
    }

    fn input_schema(&self) -> Value {
        schemars::schema_for!(ShellInput).to_value()
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(shell(input, ctx).await)
    }
}

async fn shell(input: Value, ctx: &Context) -> Result<String, String> {
    shell_with_proxy(input, ctx, Proxy::start).await
}

async fn shell_with_proxy<F: Future<Output = io::Result<Proxy>> + Send>(
    input: Value,
    ctx: &Context,
    start_proxy: impl FnOnce(AskSite) -> F,
) -> Result<String, String> {
    let ShellInput {
        command,
        timeout_seconds,
        outside: _,
    } = serde_json::from_value(input)
        .map_err(|error| format!("shell takes {{ command, timeout_seconds?, outside? }}: {error}"))?;
    if command.trim().is_empty() {
        return Err("shell needs a command to run".to_owned());
    }
    let seconds = timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS);
    if !(1..=MAX_TIMEOUT_SECONDS).contains(&seconds) {
        return Err(format!(
            "timeout_seconds must be from 1 to {MAX_TIMEOUT_SECONDS}, not {seconds}"
        ));
    }
    project::check_cancelled(ctx)?;
    // The pty library runs in the home directory when the one it is given is missing.
    let root = project::root(ctx).await?;
    // The proxy lives as long as the command, and it must exist before anything runs.
    let proxy = match (&ctx.fence, &ctx.sites) {
        (Some(_), Some(sites)) => Some(
            start_proxy(sites.counted())
                .await
                .map_err(|error| format!("cannot start the sandbox network proxy: {error}"))?,
        ),
        _ => None,
    };
    let fence = ctx.fence.clone().map(|fence| Fence {
        proxy: proxy.as_ref().map(Proxy::port),
        ..fence
    });
    let job = Job {
        cwd: &root,
        command: &command,
        env: &ctx.env,
        fence: fence.as_ref(),
        sites: ctx.sites.as_ref(),
    };
    let text = run(job, Duration::from_secs(seconds), &ctx.cancel).await?;
    let refused = proxy.as_ref().map(Proxy::refused).unwrap_or_default();
    if !refused.is_empty() {
        return Ok(format!("{text}\n[not allowed to reach: {}]", refused.join(", ")));
    }
    // The last line says how a command failed; one that worked has none.
    let failed = text
        .lines()
        .next_back()
        .is_some_and(|line| line.starts_with("[exit code "));
    // Seatbelt's own words count even when a later command on the line worked.
    let held = text.to_ascii_lowercase().contains("operation not permitted");
    if job.fence.is_some() && (held || failed && hit_the_fence(&text)) {
        return Ok(format!("{text}\n{FENCED}"));
    }
    Ok(text)
}

/// What the model reads after a command that seems to have failed on the sandbox.
const FENCED: &str = "[this ran in the sandbox, which seems to have held it back: no writing outside the project, no keys, and the network only through HTTP and HTTPS. Send it again with `outside` set to the reason if it needs more]";

/// Whether the output reads like a command that was held back.
fn hit_the_fence(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "permission denied",
        "read-only file system",
        "eperm",
        "eacces",
        "could not resolve",
        "couldn't resolve",
        "enotfound",
        "eai_again",
        "network is unreachable",
        "failed to connect",
        "connection refused",
        "couldn't connect",
        "name resolution",
        "nodename nor servname",
    ]
    .iter()
    .any(|sign| text.contains(sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::Environment;
    use crate::sites::Sites;
    use crate::tool::ClosedFiles;
    use serde_json::json;
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn a_failed_proxy_start_returns_an_error_and_runs_nothing() {
        let dir = std::env::temp_dir().join(format!("ez-tools-proxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let marker = dir.join("ran.txt");
        let ctx = Context {
            cwd: dir.clone(),
            cancel: CancellationToken::new(),
            env: Environment::current(),
            readable: Vec::new(),
            closed: ClosedFiles::default(),
            fence: Some(Fence {
                root: dir.clone(),
                home: dir.join("home"),
                readable: Vec::new(),
                temporary: Vec::new(),
                secrets: Vec::new(),
                copies: Vec::new(),
                allowed: Vec::new(),
                denied: Vec::new(),
                proxy: None,
            }),
            sites: Some(Sites::new(Arc::new(|_| Box::pin(async { true })))),
        };
        let command = format!("touch '{}'", marker.display());
        let result = shell_with_proxy(json!({ "command": command }), &ctx, |_| async {
            Err(io::Error::other("no port available"))
        })
        .await;
        assert_eq!(
            result.as_ref().err().map(String::as_str),
            Some("cannot start the sandbox network proxy: no port available"),
            "{result:?}"
        );
        assert!(!marker.exists(), "the command ran without its proxy");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
