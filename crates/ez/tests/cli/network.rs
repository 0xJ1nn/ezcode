//! Process tests that talk to a local HTTP listener.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Output;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("ez-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for part in ["work", "config/ezcode", "cache/ezcode", "state"] {
            std::fs::create_dir_all(dir.join(part))?;
        }
        // A fresh copy, so that no run asks for the list of models.
        std::fs::write(
            dir.join("cache/ezcode/catalog-7.json"),
            r#"{"models":[],"providers":[]}"#,
        )?;
        Ok(Self(dir))
    }
    fn write_config(&self, base_url: &str, mode: &str) -> std::io::Result<()> {
        let value = serde_json::json!({
            "onboarded": true,
            "provider": "lab",
            "model": "scripted",
            "base_url": base_url,
            "permissions": { "mode": mode },
        });
        let text = serde_json::to_vec(&value).map_err(std::io::Error::other)?;
        std::fs::write(self.0.join("config/ezcode/config.jsonc"), text)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ez"));
        command
            .args(args)
            .current_dir(self.0.join("work"))
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null());
        command
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn read_request(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or_default();
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}
fn send_reply(stream: &mut TcpStream, text: &str) -> std::io::Result<()> {
    let delta = serde_json::json!({ "choices": [{ "delta": { "content": text }, "finish_reason": null }] });
    let end = serde_json::json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }] });
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {delta}\n\ndata: {end}\n\ndata: [DONE]\n\n"
    )
}
type ReplyServer = (String, mpsc::Receiver<String>, JoinHandle<std::io::Result<()>>);
fn reply_server(text: &'static str) -> std::io::Result<ReplyServer> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/v1", listener.local_addr()?);
    let (seen, body) = mpsc::channel();
    let server = std::thread::spawn(move || -> std::io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        let request = read_request(&mut stream)?;
        let _ = seen.send(request);
        send_reply(&mut stream, text)
    });
    Ok((address, body, server))
}
#[test]
fn a_text_prompt_reads_stdin_and_no_session_leaves_no_log() -> std::io::Result<()> {
    let (address, seen, server) = reply_server("hi there")?;
    let home = Home::new("reply")?;
    home.write_config(&address, "build")?;
    let mut child = home
        .command(&["-p", "--no-session"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(b"first line\nsecond\r\n")?;
    }
    let output = child.wait_with_output()?;
    server
        .join()
        .map_err(|_| std::io::Error::other("mock server panicked"))??;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hi there\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    let body = seen.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    assert!(body.contains("first line\\nsecond"), "{body}");
    assert!(!home.0.join("state/ezcode/sessions").exists());
    Ok(())
}
#[test]
fn commands_flags_and_errors_work_together() -> std::io::Result<()> {
    let home = Home::new("flags")?;
    home.write_config("http://127.0.0.1:9/v1", "build")?;
    let missing = home.command(&["-p", "hi", "-r", "no-such"]).output()?;
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("there is no session `no-such`"));
    let output = home.command(&["-r"]).output()?;
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("needs a session id"));
    let help = home.command(&["doctor", "--help"]).output()?;
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("ez doctor"));
    let version = home.command(&["--json", "--version"]).output()?;
    assert_eq!(version.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&version.stdout).starts_with("ez "));
    for args in [
        &["--mode", "ask", "doctor"][..],
        &["-y", "import", "--dry-run"],
        &["--dry-run", "import"],
    ] {
        let output = home.command(args).output()?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for args in [
        &["--no-session", "doctor"][..],
        &["--dry-run", "doctor"],
        &["-p", "--json", "hi"],
        &["doctor", "-p", "hi"],
    ] {
        let output = home.command(args).output()?;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).starts_with("ez: "), "{args:?}");
    }
    for args in [&["-p"][..], &["--json"]] {
        let output = home.command(args).output()?;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("standard input"));
    }
    let output = home.command(&["-p", "--help"]).output()?;
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage:"));
    let status = home.command(&["server"]).output()?;
    let line = "the background server is not running";
    assert!(String::from_utf8_lossy(&status.stdout).starts_with(line));
    let stop = home.command(&["server", "stop"]).output()?;
    assert_eq!(stop.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&stop.stdout), format!("{line}\n"));
    #[cfg(unix)]
    for args in [&["schema"][..], &["doctor"], &["--help"]] {
        let mut child = home
            .command(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        drop(child.stdout.take());
        let output = child.wait_with_output()?;
        let says = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {says}");
        assert!(
            !says.contains("panicked") && !says.contains("Broken pipe"),
            "{args:?}: {says}"
        );
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn commands_without_a_folder_work_in_a_deleted_cwd() -> std::io::Result<()> {
    let home = Home::new("gone")?;
    home.write_config("http://127.0.0.1:9/v1", "build")?;
    let run = |args: &[&str]| -> std::io::Result<Output> {
        Command::new("sh")
            .arg("-c")
            .arg("d=$(mktemp -d); cd \"$d\"; rmdir \"$d\"; exec \"$@\"")
            .arg("sh")
            .arg(env!("CARGO_BIN_EXE_ez"))
            .args(args)
            .current_dir(home.0.join("work"))
            .env("HOME", &home.0)
            .env("XDG_CONFIG_HOME", home.0.join("config"))
            .env("XDG_CACHE_HOME", home.0.join("cache"))
            .env("XDG_STATE_HOME", home.0.join("state"))
            .stdin(Stdio::null())
            .output()
    };
    for args in [&["--version"][..], &["--help"], &["schema"], &["server"], &["doctor"]] {
        let output = run(args)?;
        let says = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {says}");
        assert!(!says.contains("shell-init"), "{args:?}: {says}");
    }
    let output = run(&["-p", "hi"])?;
    let says = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        says.contains("cannot read the current folder") && !says.contains("shell-init"),
        "{says}"
    );
    Ok(())
}
#[cfg(unix)]
fn signal_stops_headless(signal: &str, code: i32) -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/v1", listener.local_addr()?);
    let (ready_tx, ready_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let server = std::thread::spawn(move || -> std::io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        let _ = read_request(&mut stream)?;
        ready_tx.send(()).map_err(|_| std::io::Error::other("ready"))?;
        let _ = release_rx.recv();
        Ok(())
    });
    let home = Home::new(&format!("signal{}", &signal[1..]))?;
    home.write_config(&address, "build")?;
    let child = home
        .command(&["--json", "go"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = child.id().to_string();
    ready_rx
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| std::io::Error::other("no request"))?;
    assert!(Command::new("kill").arg(signal).arg(pid).status()?.success());
    let output = child.wait_with_output()?;
    let _ = release_tx.send(());
    server
        .join()
        .map_err(|_| std::io::Error::other("mock server panicked"))??;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{stderr}");
    assert!(stdout.contains("\"type\":\"turn.stopped\""), "{stdout}");
    assert!(
        !stderr.contains("panicked") && !stderr.contains("Broken pipe"),
        "{stderr}"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn sigint_stops_a_headless_turn_with_130() -> std::io::Result<()> {
    signal_stops_headless("-INT", 130)
}

#[cfg(unix)]
#[test]
fn sigterm_stops_a_headless_turn_with_143() -> std::io::Result<()> {
    signal_stops_headless("-TERM", 143)
}

#[test]
fn resume_keeps_its_model_and_accepts_an_override() -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/v1", listener.local_addr()?);
    let (seen_tx, seen) = mpsc::channel();
    let server = std::thread::spawn(move || -> std::io::Result<()> {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept()?;
            let request = read_request(&mut stream)?;
            let _ = seen_tx.send(request);
            send_reply(&mut stream, "ok")?;
        }
        Ok(())
    });
    let home = Home::new("resume-model")?;
    let write_config = |model: &str| -> std::io::Result<()> {
        let value = serde_json::json!({
            "onboarded": true,
            "provider": "lab",
            "model": model,
            "base_url": address,
            "permissions": { "mode": "build" },
        });
        std::fs::write(
            home.0.join("config/ezcode/config.jsonc"),
            serde_json::to_vec(&value).map_err(std::io::Error::other)?,
        )
    };
    write_config("old")?;
    let first = home.command(&["-p", "hi"]).output()?;
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let sessions = home.0.join("state/ezcode/sessions");
    let id = std::fs::read_dir(&sessions)?
        .flatten()
        .find_map(|entry| {
            let path = entry.path();
            (path.extension().is_some_and(|kind| kind == "jsonl"))
                .then(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
                .flatten()
        })
        .unwrap_or_default();
    assert!(!id.is_empty(), "a session log was saved");

    write_config("new")?;
    let resumed = home.command(&["-p", "--no-session", "-r", &id, "again"]).output()?;
    assert_eq!(
        resumed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&resumed.stderr)
    );
    let overridden = home
        .command(&[
            "-p",
            "--no-session",
            "-r",
            &id,
            "--model",
            "lab/override",
            "once",
            "more",
        ])
        .output()?;
    assert_eq!(
        overridden.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&overridden.stderr)
    );
    server
        .join()
        .map_err(|_| std::io::Error::other("mock server panicked"))??;
    let bodies: Vec<serde_json::Value> = seen
        .try_iter()
        .filter_map(|body| serde_json::from_str(&body).ok())
        .collect();
    assert_eq!(bodies.len(), 3, "{bodies:?}");
    assert_eq!(
        bodies[0].pointer("/model").and_then(serde_json::Value::as_str),
        Some("old")
    );
    assert_eq!(
        bodies[1].pointer("/model").and_then(serde_json::Value::as_str),
        Some("old"),
        "resuming uses the saved session's model, not the changed config"
    );
    assert_eq!(
        bodies[2].pointer("/model").and_then(serde_json::Value::as_str),
        Some("override"),
        "an explicit --model override wins on resume"
    );
    let bad = home
        .command(&["-p", "--no-session", "-r", "../escape", "hi"])
        .output()?;
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("invalid session id"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
    Ok(())
}
