//! Print and JSON mode: one turn without a screen.

use std::io::IsTerminal;
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};
use ez_core::config::Config;
use ez_core::{AllowTrustedGate, DenyAllGate, EventBus, SessionStore, TurnEnd, visible_text};
use ez_models::{Catalog, default_catalog_cache_path, installed_models, local_address};
use ez_protocol::ModelId;
use ez_tools::Environment;
use tokio_util::sync::CancellationToken;

use crate::providers::{Configured, connect, find_key};
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::{session_setup, skills_for};

/// What a headless turn writes to stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// What the model said.
    Text,
    /// Every event, one JSON object per line.
    Events,
}

/// How long to wait for the list of models when there is no recent copy.
const CATALOG_WAIT: Duration = Duration::from_secs(5);

/// Runs one turn and prints it. `allow_trusted` answers yes wherever the screen would ask.
pub(crate) async fn run_headless(
    cfg: &Config,
    cwd: &Path,
    prompt: &str,
    output: Output,
    allow_trusted: bool,
) -> Result<()> {
    let model = ModelId {
        provider: cfg.provider.clone(),
        id: cfg.model.clone(),
    };
    let cache = default_catalog_cache_path();
    let mut catalog = Catalog::load(cache.as_deref(), None);
    // Without it the model is not told how hard to think. A turn does not wait long for it, though.
    let _ = tokio::time::timeout(CATALOG_WAIT, catalog.refresh(cache.as_deref())).await;
    if local_address(&model.provider).is_some() {
        let own = cfg
            .base_url
            .as_deref()
            .map(|address| (model.provider.as_str(), address));
        catalog.set_local(installed_models(own).await, cache.as_deref());
    }
    let env = Environment::current();
    let key = find_key(&model.provider, &env).await;
    let provider = connect(&model, &Configured::new(cfg), &catalog, &env, key)?;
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
    let tools = BuiltinTools::new(skills_for(cwd), env);
    let cancel = CancellationToken::new();
    let end = if allow_trusted {
        session
            .run_turn(prompt, &provider, &tools, &AllowTrustedGate, cancel)
            .await
    } else {
        session.run_turn(prompt, &provider, &tools, &DenyAllGate, cancel).await
    };
    if let Some(error) = session.take_save_error() {
        eprintln!("ez: this session is no longer saved: {error}");
    }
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
