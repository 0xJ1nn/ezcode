//! Subcommand implementations: `doctor`, `import` and `update`.

use std::path::Path;
use std::process::Command;

use anyhow::Result;
use ez_core::config::Config;
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_tui::theme::Capabilities;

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
            // sqlite3 adds a date and a long hash to its version.
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .chars()
                    .take(40)
                    .collect::<String>()
            });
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
