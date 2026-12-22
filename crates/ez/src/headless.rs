//! Print and JSON mode: one turn without a screen.

use std::io::IsTerminal;
use std::path::Path;

use anyhow::{Result, bail};
use ez_core::config::Config;
use ez_core::{AllowTrustedGate, DenyAllGate, EventBus, SessionStore, TurnEnd, visible_text};
use tokio_util::sync::CancellationToken;

use crate::providers::connect;
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::session_setup;

/// What a headless turn writes to stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// What the model said.
    Text,
    /// Every event, one JSON object per line.
    Events,
}

/// Runs one turn and prints it. `allow_trusted` answers yes wherever the screen would ask.
pub(crate) async fn run_headless(
    cfg: &Config,
    cwd: &Path,
    prompt: &str,
    output: Output,
    allow_trusted: bool,
) -> Result<()> {
    let provider = connect(&cfg.provider, cfg.base_url.as_deref())?;
    let bus = EventBus::default();
    let printer = (output == Output::Events).then(|| {
        let mut events = bus.subscribe();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                if let Ok(line) = serde_json::to_string(&event) {
                    println!("{line}");
                }
            }
        })
    });
    let log = ez_core::session_log::default_sessions_dir().and_then(|dir| SessionStore::open(dir).ok());
    let mut session = ez_core::Session::start(session_setup(ez_core::clock::new_session_id(), cwd, cfg, bus, log));
    let tools = BuiltinTools::default();
    let cancel = CancellationToken::new();
    let end = if allow_trusted {
        session
            .run_turn(prompt, &provider, &tools, &AllowTrustedGate, cancel)
            .await
    } else {
        session.run_turn(prompt, &provider, &tools, &DenyAllGate, cancel).await
    };
    drop(session);
    if let Some(printer) = printer {
        let _ = printer.await;
    }
    match end {
        TurnEnd::Done(text) => {
            if output == Output::Text {
                // Into a file or a pipe goes exactly what the model wrote.
                if std::io::stdout().is_terminal() {
                    println!("{}", visible_text(&text));
                } else {
                    println!("{text}");
                }
            }
            Ok(())
        }
        TurnEnd::Stopped => bail!("stopped"),
        TurnEnd::Failed(message) => bail!("{message}"),
    }
}
