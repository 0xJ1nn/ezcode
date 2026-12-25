//! Two programs that write one session log: who waits, and how a half-written line is mended.

use std::path::PathBuf;

use ez_core::SessionStore;
use ez_protocol::Event;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ez-store-lock-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn said(text: &str) -> Event {
    Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    }
}

fn event_line(text: &str) -> String {
    let Ok(mut line) = serde_json::to_string(&said(text)) else {
        return String::new();
    };
    line.push('\n');
    line
}

#[test]
fn append_waits_for_the_log_lock_and_releases_it() {
    let dir = folder("lock");
    let Ok(store) = SessionStore::open(&dir) else { return };
    let Ok(mut log) = store.open_log("s-1") else { return };
    let Ok(held) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(store.log_path("s-1"))
    else {
        return;
    };
    assert!(held.lock().is_ok());
    let (started, ready) = std::sync::mpsc::channel();
    let (done, finished) = std::sync::mpsc::channel();
    let writer = std::thread::spawn(move || {
        let _ = started.send(());
        let result = log.append(&said("locked"));
        let _ = done.send(result.is_ok());
    });
    assert!(ready.recv().is_ok());
    let early = finished.recv_timeout(std::time::Duration::from_millis(200));
    assert!(matches!(early, Err(std::sync::mpsc::RecvTimeoutError::Timeout)));
    assert!(held.unlock().is_ok());
    let late = finished.recv_timeout(std::time::Duration::from_secs(5));
    assert!(matches!(late, Ok(true)));
    assert!(writer.join().is_ok());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opening_a_log_repairs_under_the_lock() {
    let dir = folder("open-lock");
    let Ok(store) = SessionStore::open(&dir) else { return };
    let valid = event_line("first");
    assert!(std::fs::write(store.log_path("s-1"), valid.trim_end_matches('\n')).is_ok());
    let Ok(held) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(store.log_path("s-1"))
    else {
        return;
    };
    assert!(held.lock().is_ok());
    let (started, ready) = std::sync::mpsc::channel();
    let (done, finished) = std::sync::mpsc::channel();
    let opened = store.clone();
    let opener = std::thread::spawn(move || {
        let _ = started.send(());
        let result = opened.open_log("s-1");
        let _ = done.send(result.is_ok());
    });
    assert!(ready.recv().is_ok());
    let early = finished.recv_timeout(std::time::Duration::from_millis(200));
    assert!(matches!(early, Err(std::sync::mpsc::RecvTimeoutError::Timeout)));
    assert!(held.unlock().is_ok());
    let late = finished.recv_timeout(std::time::Duration::from_secs(5));
    assert!(matches!(late, Ok(true)));
    assert!(opener.join().is_ok());
    assert_eq!(store.load("s-1").map(|events| events.len()).ok(), Some(1));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn append_repairs_a_last_line_without_a_newline() {
    let dir = folder("append-tail");
    let Ok(store) = SessionStore::open(&dir) else { return };
    let Ok(mut log) = store.open_log("s-1") else { return };
    assert!(std::fs::write(store.log_path("s-1"), event_line("first").trim_end_matches('\n')).is_ok());
    assert!(log.append(&said("second")).is_ok());
    assert_eq!(store.load("s-1").map(|events| events.len()).ok(), Some(2));

    let mut cut = event_line("first");
    cut.push_str("{half");
    let Ok(mut log) = store.open_log("s-2") else { return };
    assert!(std::fs::write(store.log_path("s-2"), cut).is_ok());
    assert!(log.append(&said("second")).is_ok());
    assert_eq!(store.load("s-2").map(|events| events.len()).ok(), Some(2));
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn append_cuts_a_half_written_line_back() {
    if std::env::var_os("EZ_STORE_FILE_LIMIT").is_none() {
        let Ok(exe) = std::env::current_exe() else { return };
        let exe = exe.to_string_lossy().into_owned();
        let script = "trap '' XFSZ; ulimit -f 1; exec \"$0\" --exact append_cuts_a_half_written_line_back --nocapture";
        let ran = std::process::Command::new("sh")
            .args(["-c", script, &exe])
            .env("EZ_STORE_FILE_LIMIT", "1")
            // Through pipes: the limit would also stop a test run that writes to a file.
            .output();
        assert!(ran.as_ref().is_ok_and(|ran| ran.status.success()), "{ran:?}");
        return;
    }
    let dir = folder("half-write");
    let Ok(store) = SessionStore::open(&dir) else { return };
    let Ok(mut log) = store.open_log("s-1") else { return };
    assert!(log.append(&said("keep")).is_ok());
    let before = std::fs::metadata(store.log_path("s-1")).map(|meta| meta.len()).ok();
    assert!(log.append(&said(&"x".repeat(10_000))).is_err());
    let after = std::fs::metadata(store.log_path("s-1")).map(|meta| meta.len()).ok();
    assert_eq!(after, before);
    assert_eq!(store.load("s-1").map(|events| events.len()).ok(), Some(1));
    let _ = std::fs::remove_dir_all(dir);
}
