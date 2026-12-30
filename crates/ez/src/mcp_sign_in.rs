//! `ez mcp login` and `ez mcp logout`: signing in to an MCP server in the browser, and out again.

use std::io::IsTerminal;

use anyhow::{anyhow, bail};
use ez_server::{Ended, McpServers};
use tokio::sync::oneshot;

use crate::errands::opens;
use crate::output::{agrees, say};

/// Whether ez opens the browser, or leaves that to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    /// Open the page here.
    Open,
    /// Only print where it is.
    Print,
}

/// Has the user sign in to a server. One that a project brings is shown first, unless `yes`.
pub(crate) async fn login(servers: &McpServers, name: &str, browser: Browser, yes: bool) -> anyhow::Result<()> {
    let server = servers.named(name).await.map_err(|why| anyhow!(why))?;
    let allowed = server.is_allowed();
    if !allowed && !yes {
        if !std::io::stdin().is_terminal() {
            bail!("{name} comes from this project; add --yes to sign in to it without a question");
        }
        say(&format!(
            "{name} comes from this project and is reached with:\n  {}",
            server.reached().replace('\n', "\n  ")
        ))?;
        if !agrees("Sign in to it?")? {
            return say("You are not signed in.");
        }
    }
    let sign_in = server.sign_in().await.map_err(|error| anyhow!("{name}: {error}"))?;
    let page = sign_in.page().to_owned();
    match browser {
        Browser::Open => say(&format!(
            "Sign in to {name} in your browser. If it does not open, go to:\n\n{page}\n"
        ))?,
        Browser::Print => say(&format!("To sign in to {name}, go to:\n\n{page}\n"))?,
    }
    say(
        "ez waits until you are done. If the browser is on another computer, it ends at a page that does not load:\n\
         paste the address of that page here and press enter.",
    )?;
    if browser == Browser::Open {
        // Some openers stay until the browser is closed.
        std::thread::spawn(move || opens(&page));
    }
    let done = sign_in.finish(typed()).await;
    done.map_err(|error| anyhow!("{name}: {error}"))?;
    say(&format!("You are signed in to {name}."))?;
    if !allowed {
        say(&format!("Its tools wait for your yes: ez mcp allow {name}"))?;
    }
    Ok(())
}

/// Deletes the sign-in, and says whether the server knows.
pub(crate) async fn logout(servers: &McpServers, name: &str) -> anyhow::Result<()> {
    let server = servers.named(name).await.map_err(|why| anyhow!(why))?;
    match server.sign_out().await.map_err(|error| anyhow!("{name}: {error}"))? {
        Ended::Told => say(&format!(
            "You are signed out of {name}, and the server has ended the key."
        )),
        Ended::NoWay => say(&format!(
            "You are signed out of {name}. The server cannot be told, so the key it gave out ends by itself."
        )),
        Ended::Failed(why) => say(&format!(
            "You are signed out of {name} on this computer. The server could not be told: {why}"
        )),
    }
}

/// The next line the user types. A thread of its own reads it, since nothing ends such a wait.
async fn typed() -> Option<String> {
    let (tell, line) = oneshot::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        while std::io::stdin().read_line(&mut text).is_ok_and(|read| read > 0) {
            if !text.trim().is_empty() {
                let _ = tell.send(text);
                return;
            }
            text.clear();
        }
    });
    line.await.ok()
}
