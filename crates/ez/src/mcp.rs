//! `ez mcp`: lists the MCP servers of this folder, takes the user's yes to one of them, and signs in to one.

use std::io::IsTerminal;
use std::path::Path;

use anyhow::{anyhow, bail};
use ez_core::visible_text;
use ez_protocol::{Environment, ServerStatus, Source};
use ez_server::{McpError, McpServers, PROJECT_MCP_FILE, mcp_in_words};

use crate::args::McpAction;
use crate::mcp_sign_in::{login, logout};
use crate::output::{agrees, say};

/// Does what the user wants with the servers of `cwd`. With `yes`, nothing is asked.
pub(crate) fn mcp(cwd: &Path, wanted: &McpAction, yes: bool) -> anyhow::Result<()> {
    let config = ez_core::load_config(ez_core::user_config_path().as_deref(), cwd)?.config;
    let servers = McpServers::new(&config, cwd, Environment::current());
    let runtime = tokio::runtime::Runtime::new()?;
    let done = runtime.block_on(async {
        match wanted {
            McpAction::List => list(&servers).await,
            McpAction::Allow(name) => allow(&servers, name, yes).await,
            McpAction::Login { name, browser } => login(&servers, name, *browser, yes).await,
            McpAction::Logout(name) => logout(&servers, name).await,
            McpAction::Forget(name) => {
                servers
                    .named(name)
                    .await
                    .map_err(|why| anyhow!(why))?
                    .forget()
                    .map_err(|why| anyhow!(why))?;
                say(&format!("Your yes to {name} is taken back."))
            }
        }
    });
    // Servers get a moment to end by themselves.
    runtime.shutdown_timeout(std::time::Duration::from_secs(5));
    done
}

async fn list(servers: &McpServers) -> anyhow::Result<()> {
    let (rows, problems) = servers.rows().await;
    if rows.is_empty() && problems.is_empty() {
        return say("No MCP servers. Name one under mcp in your config, or in the .mcp.json of a project.");
    }
    for row in rows {
        let from = match row.source {
            Source::User => "your config",
            Source::Project => PROJECT_MCP_FILE,
        };
        let state = mcp_in_words(&row.status, &row.name);
        say(&format!("{}  {state}\n  {} ({from})", row.name, row.reached))?;
    }
    for problem in problems {
        say(&problem)?;
    }
    Ok(())
}

async fn allow(servers: &McpServers, name: &str, yes: bool) -> anyhow::Result<()> {
    let server = servers.named(name).await.map_err(|why| anyhow!(why))?;
    if !yes && !std::io::stdin().is_terminal() {
        bail!("nothing was allowed; add --yes to allow without a question");
    }
    say(&format!(
        "{name} is reached with:\n  {}",
        server.reached().replace('\n', "\n  ")
    ))?;
    if !yes && !agrees("Start it to see its tools?")? {
        return say("Nothing was allowed.");
    }
    let found = server.look().await.map_err(|error| match error {
        McpError::NeedsSignIn => anyhow!("{name} {}", mcp_in_words(&ServerStatus::NeedsSignIn, name)),
        error => anyhow!("{name}: {error}"),
    })?;
    for change in &found.changed {
        say(&format!("Since your last yes: {change}"))?;
    }
    for (tool, mark) in &found.tools {
        say(&format!(
            "\n{tool}\n  {}",
            visible_text(&mark.description).trim().replace('\n', "\n  ")
        ))?;
    }
    let count = match found.tools.len() {
        1 => "this tool".to_owned(),
        more => format!("these {more} tools"),
    };
    if !yes && !agrees(&format!("Allow {name} with {count}?"))? {
        return say("Nothing was allowed.");
    }
    server.agree(found).map_err(|why| anyhow!(why))?;
    say(&format!(
        "{name} is allowed. Its tools still follow your permission mode."
    ))
}
