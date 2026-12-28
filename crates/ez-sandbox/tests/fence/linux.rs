//! Ways out that only Linux has.

use std::process::Command;

use ez_sandbox::Fence;

use crate::place::{HELPER, Place, is_available};

#[test]
fn programs_outside_cannot_be_reached_through_their_socket() {
    if !is_available() {
        return;
    }
    let place = Place::new("socket");
    let socket = place.root().join("s");
    let listener = std::os::unix::net::UnixListener::bind(&socket);
    assert!(listener.is_ok(), "{listener:?}");
    let reached = Command::new(HELPER).arg(&socket).status();
    assert!(
        reached.is_ok_and(|status| status.success()),
        "it answers without the sandbox"
    );
    let (worked, text) = place.run(&format!("{HELPER} s"));
    assert!(!worked && text.contains("not permitted"), "{text}");
}

#[test]
fn a_command_cannot_leave_through_a_namespace_of_its_own() {
    if !is_available() {
        return;
    }
    let place = Place::new("namespace");
    let (worked, text) = place.run("unshare --user --map-root-user true");
    assert!(!worked && text.contains("not permitted"), "{text}");
}

#[test]
fn nothing_made_for_a_command_stays_behind() {
    if !is_available() {
        return;
    }
    let place = Place::new("behind");
    let (_, inside) = place.run("ls -a . .git");
    assert!(inside.contains(".vscode") && inside.contains("commondir"), "{inside}");
    for gone in [".vscode", ".envrc", ".git/commondir", ".git/modules"] {
        assert!(!place.root().join(gone).exists(), "{gone}");
    }
}

#[test]
fn a_server_adds_nothing_at_the_top_of_the_project() {
    if !is_available() {
        return;
    }
    let place = Place::new("server");
    assert!(std::fs::create_dir_all(place.root().join("build")).is_ok());
    let run = |line: &str| {
        let fenced = place
            .fence()
            .wrap_server("/bin/sh", &["-c".to_owned(), line.to_owned()]);
        place.start(fenced)
    };
    let (worked, text) = run("touch build/made && test ! -e .vscode && test ! -e .envrc");
    assert!(worked, "{text}");
    for line in ["mkdir .vscode", "touch made", "touch .git/made", "cat .env"] {
        let (worked, text) = run(line);
        assert!(!worked, "{line}\n{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_is_reached_through_the_proxy_only() {
    if !is_available() {
        return;
    }
    let ask: ez_sandbox::AskSite = std::sync::Arc::new(|_| Box::pin(async { false }));
    let proxy = ez_sandbox::Proxy::start(ask).await;
    assert!(proxy.is_ok());
    let Ok(proxy) = proxy else { return };
    let port = Some(proxy.port());
    let run = tokio::task::spawn_blocking(move || {
        let place = Place::new("proxy");
        let fence = Fence {
            root: place.root(),
            home: place.0.join("user"),
            readable: Vec::new(),
            temporary: Vec::new(),
            secrets: Vec::new(),
            copies: Vec::new(),
            allowed: Vec::new(),
            denied: Vec::new(),
            proxy: port,
        };
        place.run_with(&fence, "curl -sS -m 10 http://example.com/")
    });
    let (_, text) = run.await.unwrap_or_default();
    assert!(text.contains("ez did not allow example.com"), "{text}");
    assert_eq!(proxy.refused(), ["example.com"]);
}
