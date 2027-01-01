#![cfg(unix)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::CodeChecks;
use ez_lsp::{LanguageServers, Setup};
use ez_protocol::{Environment, Guests, LanguageServer, Lsp};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn make_setup(dir: &std::path::Path, command: &str, guests: Guests) -> (Setup, Arc<Mutex<Vec<String>>>) {
    let told = Arc::new(Mutex::new(Vec::new()));
    let told_ref = Arc::clone(&told);
    let server = LanguageServer {
        command: Some(command.to_owned()),
        // Only `sleep` heeds it.
        args: Some(vec!["60".to_owned()]),
        wait: Some(5),
        ..LanguageServer::default()
    };
    let setup = Setup {
        lsp: Lsp::Named(BTreeMap::from([("rust".to_owned(), server)])),
        guests,
        folder: dir.to_path_buf(),
        env: Environment::current(),
        wrap: Box::new(|launch| launch),
        tell: Box::new(move |line| {
            told_ref.lock().unwrap_or_else(PoisonError::into_inner).push(line);
        }),
    };
    (setup, told)
}

#[tokio::test]
async fn real_process_that_exits_at_once_reports_once() -> TestResult {
    let dir = std::env::temp_dir().join(format!("ez-lsp-int-false-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() {}")?;

    let (setup, told) = make_setup(
        &dir,
        "false",
        Guests {
            tries: Some(0),
            ..Guests::default()
        },
    );
    let checks = LanguageServers::new(setup).ok_or("expected server")?;
    let errors = checks.check(std::slice::from_ref(&file)).await;
    assert!(errors.is_empty());
    let lines = told.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("code checks go on without it"), "{lines:?}");

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn a_server_that_cannot_start_says_why_in_its_own_words() -> TestResult {
    let dir = std::env::temp_dir().join(format!("ez-lsp-int-words-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() {}")?;

    let (mut setup, told) = make_setup(
        &dir,
        "sh",
        Guests {
            tries: Some(0),
            ..Guests::default()
        },
    );
    let Lsp::Named(servers) = &mut setup.lsp else {
        return Err("expected named servers".into());
    };
    let server = servers.get_mut("rust").ok_or("expected server")?;
    server.args = Some(vec![
        "-c".to_owned(),
        "echo 'error: not installed' >&2; exit 1".to_owned(),
    ]);
    let checks = LanguageServers::new(setup).ok_or("expected server")?;
    assert!(checks.check(std::slice::from_ref(&file)).await.is_empty());
    let lines = told.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].ends_with(": error: not installed; code checks go on without it"),
        "{lines:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn real_process_that_hangs_hits_start_limit() -> TestResult {
    let dir = std::env::temp_dir().join(format!("ez-lsp-int-sleep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() {}")?;

    let (setup, told) = make_setup(
        &dir,
        "sleep",
        Guests {
            start: Some(1),
            tries: Some(0),
            ..Guests::default()
        },
    );
    let checks = LanguageServers::new(setup).ok_or("expected server")?;
    let errors = checks.check(std::slice::from_ref(&file)).await;
    assert!(errors.is_empty());
    let lines = told.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("did not finish starting within 1s"), "{lines:?}");

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
