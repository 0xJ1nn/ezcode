//! Subcommand implementations: `doctor`, `import` and `update`.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use anyhow::Result;
use ez_core::oauth_tokens::load_oauth_tokens;
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_models::{Catalog, default_catalog_cache_path};
use ez_protocol::{Config, Environment, ModelEntry};
use ez_tui::theme::Capabilities;

use crate::output;
use ez_server::{key_variable_with, models_here, remember_key, saved_keys};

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
    let cfg_path = ez_core::user_config_path();
    let loaded = ez_core::load_config(cfg_path.as_deref(), cwd);
    rows.push((
        "setup".to_owned(),
        "config".to_owned(),
        if loaded.is_ok() { "pass" } else { "fail" },
        match &loaded {
            Ok(_) => cfg_path
                .as_ref()
                .map_or_else(|| "defaults".to_owned(), |p| p.display().to_string()),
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
            Ok(_) if cfg!(target_os = "windows") => "Windows Credential Manager".to_owned(),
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
    let cfg = loaded.map(|loaded| loaded.config).unwrap_or_default();
    rows.extend(model_rows(&cfg, &env, has_keychain));
    rows
}

fn model_rows(cfg: &Config, env: &Environment, has_keychain: bool) -> Vec<(String, String, &'static str, String)> {
    let user: BTreeSet<String> = cfg.providers.keys().cloned().chain(saved_keys()).collect();
    let current = (!cfg.provider.is_empty()).then(|| cfg.provider.clone());
    let cached = Catalog::load(default_catalog_cache_path().as_deref(), None);
    let key_env = |name: &str| {
        let own = cfg.providers.get(name).and_then(|provider| provider.key_env.as_deref());
        let listed = cached.list.provider(name).and_then(|entry| entry.key_env.as_deref());
        key_variable_with(name, own, listed, env)
    };
    let in_env =
        |name: &str| KeychainStore::key_in_env_named_with(name, key_env(name).as_deref(), |variable| env.get(variable));
    let mut names: BTreeSet<String> = cached
        .list
        .providers
        .keys()
        .filter(|name| {
            // `gemini` is an alias for `google` with no catalog models; skip auto-discovering it or empty providers.
            name.as_str() != "gemini"
                && (!cached.list.is_listed || cached.list.models_of(name).next().is_some())
                && in_env(name).is_some()
        })
        .cloned()
        .collect();
    names.extend(user.iter().cloned());
    names.extend(current.iter().cloned());
    if has_keychain {
        for oauth_provider in ["openai", "google"] {
            if load_oauth_tokens(&KeychainStore, oauth_provider)
                .ok()
                .flatten()
                .is_some()
            {
                let _ = remember_key(oauth_provider);
                names.insert(oauth_provider.to_owned());
            }
        }
    }
    let answering: BTreeSet<String> = ask_servers(cfg, &cached)
        .into_iter()
        .map(|entry| entry.provider)
        .collect();
    names.extend(answering.iter().cloned());
    let row = |name: String| {
        let found_env = in_env(&name);
        let written = found_env.as_ref().map(|(_, value)| value.clone());
        let has_oauth = has_keychain
            && matches!(name.as_str(), "openai" | "openai-responses" | "google" | "gemini")
            && load_oauth_tokens(&KeychainStore, &name).ok().flatten().is_some();
        let key = if has_keychain && (user.contains(&name) || current.as_deref() == Some(name.as_str())) {
            KeychainStore.resolve_provider_key_with(&name, key_env(&name).as_deref(), |variable| env.get(variable))
        } else {
            written.clone()
        };
        let (status, detail) = if has_oauth && written.is_none() {
            let label = if name == "openai" {
                "ChatGPT plan (OAuth)".to_owned()
            } else {
                "signed in (OAuth)".to_owned()
            };
            ("pass", label)
        } else if key.is_some() {
            let detail = found_env
                .filter(|(_, value)| key.as_deref() == Some(value.as_str()))
                .map(|(variable, _)| format!("key found in {variable}"));
            ("pass", detail.unwrap_or_else(|| "configured".to_owned()))
        } else if answering.contains(&name) {
            ("pass", "answering".to_owned())
        } else {
            ("info", "no key yet".to_owned())
        };
        ("models".to_owned(), name, status, detail)
    };
    names.into_iter().map(row).collect()
}

/// The models of the servers nearby. The runtime of `/doctor` cannot be waited on, so this has its own.
fn ask_servers(cfg: &Config, catalog: &Catalog) -> Vec<ModelEntry> {
    let (cfg, catalog) = (cfg.clone(), catalog.clone());
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        runtime
            .map(|runtime| runtime.block_on(models_here(&cfg, &catalog)))
            .unwrap_or_default()
    })
    .join()
    .unwrap_or_default()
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
            "info" => "INFO",
            _ => {
                failed = true;
                "FAIL"
            }
        };
        let line = if detail.is_empty() {
            format!("{group:<10} {mark:<4} {name}")
        } else {
            format!("{group:<10} {mark:<4} {name:<20} {detail}")
        };
        output::line(&ez_core::visible_text(&line.replace(['\n', '\t'], " ")))?;
    }
    Ok(if failed {
        DoctorOutcome::Failed
    } else {
        DoctorOutcome::Healthy
    })
}
