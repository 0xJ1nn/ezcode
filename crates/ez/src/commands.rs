//! Subcommand implementations: `doctor`, `import`, `update`, and provider dispatch.

use std::path::Path;
use std::process::Command;

use anyhow::Result;
use ez_core::config::Config;
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_core::{AllowTrustedGate, ApprovalGate, DenyAllGate, EventBus, Session, SessionStore};
use ez_models::{AnthropicMessages, BedrockConverse, GoogleGemini, MistralChat, OpenAiChat, OpenAiResponses};
use ez_protocol::ModelId;
use ez_tui::theme::Capabilities;
use tokio_util::sync::CancellationToken;

use crate::tools_adapter::BuiltinTools;

/// Runs diagnostic checks for terminal, config, keychain, tools, and provider env/keys.
pub fn collect_doctor_rows(cwd: &Path) -> Vec<(String, String, &'static str, String)> {
    let caps = Capabilities::detect();
    let mut rows = vec![
        (
            "terminal".to_owned(),
            "truecolor".to_owned(),
            flag(caps.truecolor),
            if caps.truecolor { "enabled" } else { "fallback palette" }.to_owned(),
        ),
        (
            "terminal".to_owned(),
            "mouse (SGR)".to_owned(),
            flag(caps.mouse),
            String::new(),
        ),
        (
            "terminal".to_owned(),
            "braille glyphs".to_owned(),
            flag(caps.braille),
            String::new(),
        ),
        (
            "terminal".to_owned(),
            "kitty keys".to_owned(),
            if caps.kitty_keys { "pass" } else { "warn" },
            if caps.kitty_keys {
                "detected"
            } else {
                "legacy keys active"
            }
            .to_owned(),
        ),
        (
            "terminal".to_owned(),
            "clipboard (OSC 52)".to_owned(),
            flag(caps.osc52),
            String::new(),
        ),
    ];
    let cfg_path = Config::user_path();
    let cfg_res = Config::load(cfg_path.as_deref(), cwd);
    rows.push((
        "setup".to_owned(),
        "config".to_owned(),
        if cfg_res.is_ok() { "pass" } else { "fail" },
        match cfg_res {
            Ok(_) => cfg_path.map_or_else(|| "defaults".to_owned(), |p| p.display().to_string()),
            Err(err) => err.to_string(),
        },
    ));
    let keychain_ok = KeychainStore.get("__probe__").is_ok();
    rows.push((
        "setup".to_owned(),
        "keychain".to_owned(),
        if keychain_ok { "pass" } else { "warn" },
        if cfg!(target_os = "macos") {
            "macOS keychain"
        } else {
            "OS keychain"
        }
        .to_owned(),
    ));
    for (bin, label) in [("git", "git"), ("sqlite3", "sqlite3")] {
        let ver = Command::new(bin)
            .arg("--version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
        rows.push((
            "setup".to_owned(),
            label.to_owned(),
            if ver.is_some() { "pass" } else { "warn" },
            ver.unwrap_or_else(|| "not found".to_owned()),
        ));
    }
    for provider in [
        "anthropic",
        "openai",
        "openrouter",
        "google",
        "deepseek",
        "mistral",
        "bedrock",
    ] {
        let ready = KeychainStore.resolve_provider_key(provider).is_some();
        rows.push((
            "models".to_owned(),
            provider.to_owned(),
            if ready { "pass" } else { "warn" },
            if ready { "configured" } else { "no key set" }.to_owned(),
        ));
    }
    rows
}

fn flag(ok: bool) -> &'static str {
    if ok { "pass" } else { "warn" }
}

/// Prints a formatted `ez doctor` report to stdout.
pub fn print_doctor(cwd: &Path) -> Result<()> {
    for (group, name, status, detail) in collect_doctor_rows(cwd) {
        let mark = match status {
            "pass" => "OK",
            "warn" => "WARN",
            _ => "FAIL",
        };
        if detail.is_empty() {
            println!("{group:<10} {mark:<4} {name}");
        } else {
            println!("{group:<10} {mark:<4} {name:<20} {detail}");
        }
    }
    Ok(())
}

/// Read-only scan showing what `ez import` would bring from other tools without mutating disk.
pub fn print_import_preview(cwd: &Path) {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let checks = [
        ("Claude Code", cwd.join("CLAUDE.md"), "rules -> AGENTS.md"),
        ("Cursor", cwd.join(".cursorrules"), "rules -> AGENTS.md"),
        (
            "MCP",
            cwd.join(".mcp.json"),
            "servers -> .ezcode/config.jsonc (disabled by default)",
        ),
    ];
    let mut found = 0usize;
    println!("import preview (read-only; nothing changed on disk)");
    for (tool, path, dest) in checks {
        if path.exists() {
            found += 1;
            println!("  found {tool:<12} {} ({dest})", path.display());
        }
    }
    if let Some(home) = home {
        for (tool, rel, dest) in [
            ("Claude Code", ".claude", "commands and read-only history"),
            ("opencode", ".config/opencode", "shared AGENTS.md and roles"),
            ("Codex", ".codex", "read-only config check"),
        ] {
            let p = home.join(rel);
            if p.exists() {
                found += 1;
                println!("  found {tool:<12} {} ({dest})", p.display());
            }
        }
    }
    if found == 0 {
        println!("  no other coding tool configs detected here or in $HOME");
    }
}

/// Prints version and update instructions cleanly without mutating binaries automatically.
pub fn print_update() {
    println!("ez {}", env!("CARGO_PKG_VERSION"));
    println!("Upgrade via Homebrew, npm, or the SHA-256 verified release tarball.");
    println!("Current repository: https://github.com/0xJ1nn/ezcode/releases");
}

/// Dispatches one headless turn against the configured provider, printing text or JSONL events.
pub async fn run_headless(cfg: &Config, cwd: &Path, prompt: &str, json_mode: bool, allow_trusted: bool) -> Result<()> {
    let model = ModelId {
        provider: cfg.provider.clone(),
        id: cfg.model.clone(),
    };
    let key = resolve_required_key(&cfg.provider, cfg.base_url.as_deref())?;
    let bus = EventBus::default();
    let mut rx = bus.subscribe();
    let printer = if json_mode {
        Some(tokio::spawn(async move {
            while let Ok(event) = rx.recv().await {
                if let Ok(line) = serde_json::to_string(&event) {
                    println!("{line}");
                }
            }
        }))
    } else {
        None
    };
    let log = ez_core::session_log::default_sessions_dir().and_then(|dir| SessionStore::open(dir).ok());
    let system = crate::tui_session::build_system_prompt(cwd);
    let mut session = Session::start(
        format!("cli-{}", std::process::id()),
        cwd,
        model.clone(),
        cfg.permissions.clone(),
        system,
        bus,
        log,
    );
    let tools = BuiltinTools::default();
    let cancel = CancellationToken::new();
    let target = ProviderTarget {
        name: &cfg.provider,
        base_url: cfg.base_url.as_deref(),
        api_key: &key,
    };
    let reply = if allow_trusted {
        run_provider_turn(target, &mut session, prompt, &tools, &AllowTrustedGate, cancel).await
    } else {
        run_provider_turn(target, &mut session, prompt, &tools, &DenyAllGate, cancel).await
    };
    drop(session);
    if let Some(handle) = printer {
        let _ = handle.await;
    }
    let text = reply.map_err(|msg| anyhow::anyhow!("{msg}"))?;
    if !json_mode {
        println!("{text}");
    }
    Ok(())
}

/// Resolves a provider API key, failing early with guidance when a cloud provider lacks credentials.
pub fn resolve_required_key(provider: &str, base_url: Option<&str>) -> Result<String> {
    if let Some(key) = KeychainStore.resolve_provider_key(provider) {
        return Ok(key);
    }
    let is_local_provider = matches!(provider, "ollama" | "lmstudio");
    let is_local_url = base_url.is_some_and(|u| u.contains("127.0.0.1") || u.contains("localhost"));
    if is_local_provider || is_local_url {
        return Ok(String::new());
    }
    let env_hint = KeychainStore::env_var_for(provider).unwrap_or("API key");
    anyhow::bail!("No API key for `{provider}`. Open Login (alt+l) in `ez` or export {env_hint}.")
}

/// Target provider endpoint and credentials for one turn.
pub struct ProviderTarget<'a> {
    /// Provider name (`anthropic`, `openai`, `ollama`, etc.).
    pub name: &'a str,
    /// Optional base URL override for local or compatible servers.
    pub base_url: Option<&'a str>,
    /// API key or bearer token (empty for local servers).
    pub api_key: &'a str,
}

/// Runs one turn against the provider named by `target`, sharing dispatch across CLI and TUI.
pub async fn run_provider_turn<G: ApprovalGate>(
    target: ProviderTarget<'_>,
    session: &mut Session,
    prompt: &str,
    tools: &BuiltinTools,
    gate: &G,
    cancel: CancellationToken,
) -> Result<String, String> {
    let key = target.api_key.to_owned();
    let base_url = target.base_url;
    match target.name {
        "anthropic" => {
            let base = base_url.unwrap_or("https://api.anthropic.com");
            let p = AnthropicMessages::new("anthropic", base, key).map_err(|e| e.to_string())?;
            session.run_turn(prompt, &p, tools, gate, cancel).await
        }
        "google" | "gemini" => {
            let base = base_url.unwrap_or("https://generativelanguage.googleapis.com");
            let p = GoogleGemini::new("google", base, key).map_err(|e| e.to_string())?;
            session.run_turn(prompt, &p, tools, gate, cancel).await
        }
        "openai-responses" => {
            let base = base_url.unwrap_or("https://api.openai.com/v1");
            let p = OpenAiResponses::new("openai", base, key).map_err(|e| e.to_string())?;
            session.run_turn(prompt, &p, tools, gate, cancel).await
        }
        "mistral" => {
            let base = base_url.unwrap_or("https://api.mistral.ai/v1");
            let p = MistralChat::new(base, key).map_err(|e| e.to_string())?;
            session.run_turn(prompt, &p, tools, gate, cancel).await
        }
        "bedrock" => {
            let region = std::env::var("AWS_REGION").unwrap_or_else(|_| "us-east-1".to_owned());
            let mut p = BedrockConverse::new(region, key).map_err(|e| e.to_string())?;
            if let Some(base) = base_url {
                p = p.with_base_url(base.to_owned());
            }
            session.run_turn(prompt, &p, tools, gate, cancel).await
        }
        other => {
            let default_base = match other {
                "ollama" => "http://localhost:11434/v1",
                "lmstudio" => "http://localhost:1234/v1",
                "openrouter" => "https://openrouter.ai/api/v1",
                "deepseek" => "https://api.deepseek.com/v1",
                _ => "https://api.openai.com/v1",
            };
            let base = base_url.unwrap_or(default_base);
            let p = OpenAiChat::new(other, base, key).map_err(|e| e.to_string())?;
            session.run_turn(prompt, &p, tools, gate, cancel).await
        }
    }
}
