//! Fake `secret-tool` checks for saving and deleting a key.

#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use ez_core::secrets::{KeychainStore, SecretStore};

/// Runs in this test binary with a fake `secret-tool` on PATH, and writes the result to the answer file.
#[test]
fn secret_tool_helper() {
    let Some(answer_path) = std::env::var_os("EZ_SECRET_TOOL_ANSWER") else {
        return;
    };
    let Ok(account) = std::env::var("EZ_SECRET_TOOL_ACCOUNT") else {
        return;
    };
    let result = if std::env::var("EZ_SECRET_TOOL_ACTION").as_deref() == Ok("delete") {
        KeychainStore.delete(&account)
    } else {
        // Larger than a pipe buffer, so a `secret-tool` that never reads fails the write.
        let secret = "x".repeat(1024 * 1024);
        KeychainStore.set(&account, &secret)
    };
    let answer = match result {
        Ok(()) => "OK".to_owned(),
        Err(error) => format!("ERR {error}"),
    };
    assert!(std::fs::write(answer_path, answer).is_ok(), "answer file is written");
}

fn ask_keychain(tag: &str, body: Option<&str>, action: &str) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("ez-keychain-{tag}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|error| format!("remove old directory: {error}"))?;
    }
    std::fs::create_dir_all(&dir).map_err(|error| format!("create directory: {error}"))?;
    if let Some(body) = body {
        let tool = dir.join("secret-tool");
        std::fs::write(&tool, format!("#!/bin/sh\n{body}\n"))
            .map_err(|error| format!("write fake secret-tool: {error}"))?;
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("make fake secret-tool executable: {error}"))?;
    }
    let answer_path = dir.join("answer");
    let exe = std::env::current_exe().map_err(|error| format!("test binary path: {error}"))?;
    let output = Command::new(exe)
        .args(["--exact", "secret_tool_helper"])
        .env("PATH", &dir)
        .env("EZ_SECRET_TOOL_ANSWER", &answer_path)
        .env("EZ_SECRET_TOOL_ACCOUNT", "ez-test")
        .env("EZ_SECRET_TOOL_ACTION", action)
        .output()
        .map_err(|error| format!("run helper test: {error}"))?;
    let answer = std::fs::read_to_string(&answer_path);
    std::fs::remove_dir_all(&dir).map_err(|error| format!("clean up directory: {error}"))?;
    assert!(
        output.status.success(),
        "helper failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    answer.map_err(|error| format!("read answer file: {error}"))
}

fn answer(result: Result<String, String>) -> String {
    result.unwrap_or_else(|error| format!("SETUP FAILED: {error}"))
}

#[test]
fn a_secret_that_does_not_reach_secret_tool_is_not_saved() {
    let said = answer(ask_keychain("closed", Some("exit 0"), "set"));
    assert!(said.starts_with("ERR "), "{said}");
    assert!(said.contains("Broken pipe") || said.contains("os error 32"), "{said}");
}

#[test]
fn a_failed_secret_tool_says_why_instead_of_the_pipe_error() {
    let said = answer(ask_keychain(
        "failed",
        Some("echo 'secret-tool: Timeout was reached' >&2\nexit 1"),
        "set",
    ));
    assert!(said.contains("no keyring is running here"), "{said}");
    assert!(said.contains("Timeout was reached"), "{said}");
    assert!(!said.contains("Broken pipe"), "{said}");
}

#[test]
fn a_secret_that_reaches_secret_tool_is_saved() {
    let said = answer(ask_keychain(
        "ok",
        Some("while read -r line; do :; done\nexit 0"),
        "set",
    ));
    assert_eq!(said, "OK");
}

#[test]
fn deleting_a_missing_entry_succeeds() {
    let said = answer(ask_keychain("absent", Some("exit 1"), "delete"));
    assert_eq!(said, "OK");
}

#[test]
fn a_failed_delete_is_reported() {
    let said = answer(ask_keychain(
        "delete-failed",
        Some("echo 'secret-tool: Cannot autolaunch D-Bus without X11 $DISPLAY' >&2\nexit 1"),
        "delete",
    ));
    assert!(said.starts_with("ERR "), "{said}");
    assert!(said.contains("no keyring is running here"), "{said}");
}

#[test]
fn a_missing_secret_tool_fails_delete() {
    let said = answer(ask_keychain("missing", None, "delete"));
    assert!(said.starts_with("ERR "), "{said}");
    assert!(said.contains("secret-tool is missing"), "{said}");
}
