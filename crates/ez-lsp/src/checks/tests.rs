#[path = "fake.rs"]
mod fake;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::CodeChecks;
use ez_protocol::{CodeError, Environment, Guests, LanguageServer, Lsp};
use serde_json::json;

use super::LanguageServers;
use crate::Setup;
use crate::known::ServerSpec;
use crate::process::{ConnectFuture, ConnectOutcome, SharedEnv};
use crate::requests::ServerError;
use fake::{FakeConn, build_harness, diag, make_temp_dir, publish_msg, told_lines};

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

#[tokio::test(start_paused = true)]
async fn error_reported_then_cleared_after_fix() -> TestResult {
    let dir = make_temp_dir("fix")?;
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() { bad }")?;
    let (checks, mut conns, _told) = build_harness(&dir, LanguageServer::default(), Guests::default())?;
    let file_for_srv = file.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        let init = conn.handshake(json!({})).await?;
        let watched = init.pointer("/params/capabilities/workspace/didChangeWatchedFiles/dynamicRegistration");
        assert_eq!(watched, None);
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&publish_msg(
            &file_for_srv,
            Some(1),
            vec![
                diag(2, 4, Some(1), "  broken thing  "),
                diag(3, 1, Some(2), "just a warning"),
                diag(4, 0, None, "missing severity error"),
            ],
        ))
        .await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&publish_msg(&file_for_srv, Some(2), vec![])).await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    let first = checks.check(std::slice::from_ref(&file)).await;
    assert_eq!(
        first,
        vec![
            CodeError {
                path: "main.rs".to_owned(),
                line: 3,
                column: 5,
                message: "broken thing".to_owned()
            },
            CodeError {
                path: "main.rs".to_owned(),
                line: 5,
                column: 1,
                message: "missing severity error".to_owned()
            },
        ]
    );

    std::fs::write(&file, "fn main() {}")?;
    let second = checks.check(std::slice::from_ref(&file)).await;
    assert!(second.is_empty());
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn stale_lower_version_is_ignored() -> TestResult {
    let dir = make_temp_dir("stale")?;
    let file = dir.join("lib.rs");
    std::fs::write(&file, "v1")?;
    let (checks, mut conns, _told) = build_harness(&dir, LanguageServer::default(), Guests::default())?;
    let f = file.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        conn.handshake(json!({})).await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&publish_msg(&f, Some(1), vec![diag(0, 0, Some(1), "old err")]))
            .await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&publish_msg(&f, Some(1), vec![diag(0, 0, Some(1), "stale v1")]))
            .await?;
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        conn.write_msg(&publish_msg(&f, Some(2), vec![diag(0, 0, Some(1), "fresh v2")]))
            .await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    let first = checks.check(std::slice::from_ref(&file)).await;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].message, "old err");
    std::fs::write(&file, "v2")?;
    let start = tokio::time::Instant::now();
    let second = checks.check(std::slice::from_ref(&file)).await;
    assert!(start.elapsed() >= std::time::Duration::from_millis(1400));
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].message, "fresh v2");
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn progress_holds_result_until_end() -> TestResult {
    let dir = make_temp_dir("progress")?;
    let file = dir.join("p.rs");
    std::fs::write(&file, "fn p() {}")?;
    let (checks, mut conns, _told) = build_harness(&dir, LanguageServer::default(), Guests::default())?;
    let f = file.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        conn.handshake(json!({})).await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&json!({
            "jsonrpc": "2.0", "method": "$/progress",
            "params": { "token": "idx", "value": { "kind": "begin" } }
        }))
        .await?;
        conn.write_msg(&publish_msg(&f, Some(1), vec![diag(0, 0, Some(1), "after progress")]))
            .await?;
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        conn.write_msg(&json!({
            "jsonrpc": "2.0", "method": "$/progress",
            "params": { "token": "idx", "value": { "kind": "end" } }
        }))
        .await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    let start = tokio::time::Instant::now();
    let errors = checks.check(std::slice::from_ref(&file)).await;
    assert!(start.elapsed() >= std::time::Duration::from_millis(2400));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].message, "after progress");
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn an_early_answer_waits_until_the_server_is_ready() -> TestResult {
    let dir = make_temp_dir("ready")?;
    let file = dir.join("r.rs");
    std::fs::write(&file, "fn r() {}")?;
    let (checks, mut conns, _told) = build_harness(&dir, LanguageServer::default(), Guests::default())?;
    let f = file.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        let init = conn.handshake(json!({})).await?;
        let asked = &init["params"]["capabilities"]["experimental"]["serverStatusNotification"];
        assert_eq!(asked, &json!(true));
        let status = |is_ready: bool| {
            json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus",
                "params": { "health": "ok", "quiescent": is_ready } })
        };
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&status(false)).await?;
        conn.write_msg(&publish_msg(&f, Some(1), Vec::new())).await?;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        conn.write_msg(&status(true)).await?;
        conn.write_msg(&publish_msg(&f, Some(1), vec![diag(0, 0, Some(1), "found when ready")]))
            .await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    let errors = checks.check(std::slice::from_ref(&file)).await;
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].message, "found when ready");
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn wait_timeout_is_told_once_per_server() -> TestResult {
    let dir = make_temp_dir("timeout")?;
    let file = dir.join("t.rs");
    std::fs::write(&file, "fn t() {}")?;
    let cfg = LanguageServer {
        wait: Some(1),
        ..LanguageServer::default()
    };
    let (checks, mut conns, told) = build_harness(&dir, cfg, Guests::default())?;

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        conn.handshake(json!({})).await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    assert!(checks.check(std::slice::from_ref(&file)).await.is_empty());
    assert!(checks.check(std::slice::from_ref(&file)).await.is_empty());
    let lines = told_lines(&told);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("not done with the project yet"));
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn dying_server_is_told_restarted_and_stops_after_tries() -> TestResult {
    let dir = make_temp_dir("dies")?;
    let file = dir.join("d.rs");
    std::fs::write(&file, "fn d() {}")?;
    let starts = Arc::new(AtomicUsize::new(0));
    let starts_ref = Arc::clone(&starts);
    let told = Arc::new(Mutex::new(Vec::new()));
    let told_ref = Arc::clone(&told);
    let setup = Setup {
        lsp: Lsp::Named(BTreeMap::from([("rust".to_owned(), LanguageServer::default())])),
        guests: Guests {
            tries: Some(1),
            ..Guests::default()
        },
        folder: dir.clone(),
        env: Environment::default(),
        wrap: Box::new(|l| l),
        tell: Box::new(move |line| {
            told_ref.lock().unwrap_or_else(PoisonError::into_inner).push(line);
        }),
    };
    let connector = Box::new(move |_: ServerSpec, _: Arc<SharedEnv>| {
        starts_ref.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { ConnectOutcome::Failed(ServerError::Closed("crashed".to_owned())) }) as ConnectFuture
    });
    let checks = LanguageServers::with_connector_for_test(setup, connector).ok_or("expected server")?;

    assert!(checks.check(std::slice::from_ref(&file)).await.is_empty());
    assert!(checks.check(std::slice::from_ref(&file)).await.is_empty());
    assert!(checks.check(std::slice::from_ref(&file)).await.is_empty());
    assert_eq!(starts.load(Ordering::SeqCst), 2);
    let lines = told_lines(&told);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("crashed; code checks go on without it"));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn new_error_in_other_file_reported_old_one_not() -> TestResult {
    let dir = make_temp_dir("other")?;
    let changed = dir.join("a.rs");
    let other = dir.join("b.rs");
    std::fs::write(&changed, "fn a() {}")?;
    std::fs::write(&other, "fn b() {}")?;
    let (checks, mut conns, _told) = build_harness(&dir, LanguageServer::default(), Guests::default())?;
    let c = changed.clone();
    let o = other.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        conn.handshake(json!({})).await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&publish_msg(&o, None, vec![diag(1, 0, Some(1), "existing")]))
            .await?;
        conn.write_msg(&publish_msg(&c, Some(1), vec![])).await?;
        let _ = conn.next_method("textDocument/didSave").await?;
        conn.write_msg(&publish_msg(
            &o,
            None,
            vec![diag(9, 0, Some(1), "existing"), diag(2, 0, Some(1), "new break")],
        ))
        .await?;
        conn.write_msg(&publish_msg(&c, Some(2), vec![])).await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    let first = checks.check(std::slice::from_ref(&changed)).await;
    assert_eq!(first.len(), 1);
    assert_eq!(
        (first[0].path.as_str(), first[0].message.as_str()),
        ("b.rs", "existing")
    );
    std::fs::write(&changed, "fn a() { 1 }")?;
    let second = checks.check(std::slice::from_ref(&changed)).await;
    assert_eq!(second.len(), 1);
    assert_eq!(
        (second[0].path.as_str(), second[0].message.as_str()),
        ("b.rs", "new break")
    );
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn pull_diagnostics_merged_without_repeats_and_requests_answered() -> TestResult {
    let dir = make_temp_dir("pull")?;
    let file = dir.join("m.rs");
    std::fs::write(&file, "fn m() {}")?;
    let cfg = LanguageServer {
        options: Some(json!({ "rust-analyzer": { "check": { "command": "clippy" } } })),
        ..LanguageServer::default()
    };
    let (checks, mut conns, _told) = build_harness(&dir, cfg, Guests::default())?;
    let f = file.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        conn.handshake(json!({ "diagnosticProvider": {} })).await?;
        conn.write_msg(&json!({
            "jsonrpc": "2.0", "id": 10, "method": "workspace/configuration",
            "params": { "items": [{ "section": "rust-analyzer.check.command" }, { "section": "missing" }] }
        }))
        .await?;
        let reply = conn.next_id(10).await?;
        assert_eq!(reply["result"], json!(["clippy", null]));
        conn.write_msg(&json!({ "jsonrpc": "2.0", "id": 11, "method": "unknown/req" }))
            .await?;
        assert_eq!(conn.next_id(11).await?["error"]["code"], json!(-32601));
        let pull = conn.next_method("textDocument/diagnostic").await?;
        let pull_id = pull["id"].clone();
        conn.write_msg(&publish_msg(&f, Some(1), vec![diag(0, 0, Some(1), "dup")]))
            .await?;
        conn.write_msg(&json!({
            "jsonrpc": "2.0", "id": pull_id,
            "result": { "kind": "full", "items": [diag(0, 0, Some(1), "dup"), diag(1, 2, Some(1), "only pull")] }
        }))
        .await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    let errors = checks.check(std::slice::from_ref(&file)).await;
    assert_eq!(
        errors,
        vec![
            CodeError {
                path: "m.rs".to_owned(),
                line: 1,
                column: 1,
                message: "dup".to_owned()
            },
            CodeError {
                path: "m.rs".to_owned(),
                line: 2,
                column: 3,
                message: "only pull".to_owned()
            },
        ]
    );
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn an_answer_from_before_the_change_is_not_mixed_into_a_new_one() -> TestResult {
    let dir = make_temp_dir("mixed")?;
    let file = dir.join("m.rs");
    std::fs::write(&file, "fn m() { bad }")?;
    let (checks, mut conns, _told) = build_harness(&dir, LanguageServer::default(), Guests::default())?;
    let f = file.clone();

    let server_task = tokio::spawn(async move {
        let mut conn = conns.recv().await.ok_or("no conn")?;
        conn.handshake(json!({ "diagnosticProvider": {} })).await?;
        let pull = conn.next_method("textDocument/diagnostic").await?;
        // Published without a version, so only the time tells what it is about.
        conn.write_msg(&publish_msg(&f, None, vec![diag(0, 0, Some(1), "published")]))
            .await?;
        let items = json!({ "kind": "full", "items": [diag(1, 0, Some(1), "pulled")] });
        conn.write_msg(&json!({ "jsonrpc": "2.0", "id": pull["id"], "result": items }))
            .await?;
        let pull = conn.next_method("textDocument/diagnostic").await?;
        let none = json!({ "kind": "full", "items": [] });
        conn.write_msg(&json!({ "jsonrpc": "2.0", "id": pull["id"], "result": none }))
            .await?;
        let pull = conn.next_method("textDocument/diagnostic").await?;
        let error = json!({ "code": -32802, "message": "cancelled" });
        conn.write_msg(&json!({ "jsonrpc": "2.0", "id": pull["id"], "error": error }))
            .await?;
        Ok::<FakeConn, Box<dyn std::error::Error + Send + Sync>>(conn)
    });

    assert_eq!(checks.check(std::slice::from_ref(&file)).await.len(), 2);
    std::fs::write(&file, "fn m() {}")?;
    assert_eq!(checks.check(std::slice::from_ref(&file)).await, []);
    std::fs::write(&file, "fn m() { }")?;
    assert_eq!(checks.check(std::slice::from_ref(&file)).await, []);
    let _conn = server_task.await??;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
