//! Subcommand implementations: `doctor`, `import` and `update`.

use std::path::Path;
use std::process::Command;

use anyhow::Result;
use ez_core::config::Config;
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_tools::Environment;
use ez_tui::theme::Capabilities;

use crate::output;

/// Runs diagnostic checks for terminal, config, keychain, tools, and provider env/keys.
pub fn collect_doctor_rows(cwd: &Path) -> Vec<(String, String, &'static str, String)> {
    let caps = Capabilities::detect();
    let mut rows = vec![
        (
            "terminal".to_owned(),
            "truecolor".to_owned(),
            flag(caps.truecolor),
            if caps.truecolor {
                "enabled"
            } else {
                "not reported by this terminal; if the colours look wrong, use: ez --look term16"
            }
            .to_owned(),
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
    let keychain = KeychainStore.get("__probe__");
    let has_keychain = keychain.is_ok();
    rows.push((
        "setup".to_owned(),
        "keychain".to_owned(),
        if has_keychain { "pass" } else { "warn" },
        match keychain {
            Ok(_) if cfg!(target_os = "macos") => "macOS keychain".to_owned(),
            Ok(_) => "OS keychain".to_owned(),
            Err(ez_core::SecretError::Backend { message, .. }) => message,
        },
    ));
    let git = Command::new("git").arg("--version").output().ok();
    let git = git.filter(|output| output.status.success());
    let git = git.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    rows.push((
        "setup".to_owned(),
        "git".to_owned(),
        if git.is_some() { "pass" } else { "warn" },
        git.unwrap_or_else(|| "not found".to_owned()),
    ));
    let env = Environment::current();
    for provider in [
        "anthropic",
        "openai",
        "openrouter",
        "google",
        "deepseek",
        "mistral",
        "bedrock",
    ] {
        // One that does not answer takes its time to say so, so it is asked only once.
        let key = if has_keychain {
            KeychainStore.resolve_provider_key(provider, |name| env.get(name))
        } else {
            KeychainStore::key_in_env(provider, |name| env.get(name))
        };
        let ready = key.is_some();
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

/// Whether a doctor report had any failing row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorOutcome {
    /// Every row passed or warned.
    Healthy,
    /// At least one row failed.
    Failed,
}

/// Prints a formatted `ez doctor` report to stdout.
pub fn print_doctor(cwd: &Path) -> Result<DoctorOutcome> {
    let mut failed = false;
    for (group, name, status, detail) in collect_doctor_rows(cwd) {
        let mark = match status {
            "pass" => "OK",
            "warn" => "WARN",
            _ => {
                failed = true;
                "FAIL"
            }
        };
        if detail.is_empty() {
            output::line(&format!("{group:<10} {mark:<4} {name}"))?;
        } else {
            output::line(&format!("{group:<10} {mark:<4} {name:<20} {detail}"))?;
        }
    }
    Ok(if failed {
        DoctorOutcome::Failed
    } else {
        DoctorOutcome::Healthy
    })
}
