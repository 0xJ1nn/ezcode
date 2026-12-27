//! CLI launcher compatibility: ezcode, prompts, headless output, usage and AGENTS.md.

#[allow(dead_code)]
#[path = "server/support.rs"]
mod support;

use std::io::Write;
use std::process::Output;
use std::process::Stdio;

use serde_json::Value;
use support::{Fallible, Home};

fn answered(home: &Home, args: &[&str], text: &str) -> Fallible<(Output, String)> {
    let child = home
        .ezcode(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let asked = home.model.asked()?;
    let body = asked.body.clone();
    asked.begin(text)?.end("")?;
    Ok((child.wait_with_output()?, body))
}

#[test]
fn ezcode_reports_its_own_version_and_documents_every_flag() -> Fallible {
    let version = std::process::Command::new(env!("CARGO_BIN_EXE_ezcode"))
        .arg("--version")
        .output()?;
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        format!("ezcode {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(version.stderr.is_empty());

    let help = std::process::Command::new(env!("CARGO_BIN_EXE_ezcode"))
        .arg("--help")
        .output()?;
    assert!(help.status.success());
    let help = String::from_utf8_lossy(&help.stdout);
    for needle in [
        "-C, --cwd",
        "-p, --prompt",
        "--print",
        "--headless",
        "--auto-approve",
        "--yolo",
        "-c, --continue",
        "--no-agents-md",
        "usage --json",
    ] {
        assert!(help.contains(needle), "help lacks {needle}:\n{help}");
    }
    assert!(help.contains("ezcode [options]"), "{help}");
    Ok(())
}

#[test]
fn usage_command_reads_the_local_log_and_skips_bad_lines() -> Fallible {
    let home = Home::new("usage-cli")?;
    let today = ez_core::clock::today_date();
    let record = serde_json::json!({
        "timestamp": format!("{today}T10:00:00Z"),
        "session_id": "s-1",
        "provider": "lab",
        "model": "scripted",
        "input_tokens": 10,
        "output_tokens": 5,
        "cache_read_tokens": 2,
        "cache_write_tokens": 3,
    });
    let log = home.root.join("data/ezcode/usage.jsonl");
    std::fs::create_dir_all(log.parent().unwrap_or(&home.root))?;
    std::fs::write(&log, format!("{}\nnot json\n", serde_json::to_string(&record)?))?;

    let output = home.ezcode(&["usage", "--json"]).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let value: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(value["today"]["input_tokens"], 10);
    assert_eq!(value["today"]["output_tokens"], 5);
    assert_eq!(value["today"]["cache_read_tokens"], 2);
    assert_eq!(value["today"]["total_tokens"], 17);
    assert_eq!(value["today"]["sessions"], 1);
    assert_eq!(value["today"]["prompts"], 1);
    assert_eq!(value["by_day"][0]["date"], today);
    assert_eq!(value["by_day"][0]["total_tokens"], 17);
    assert_eq!(value["by_day"][0]["prompts"], 1);
    assert_eq!(value["by_model"][0]["provider"], "lab");
    assert_eq!(value["by_model"][0]["model"], "scripted");
    assert_eq!(value["by_model"][0]["total_tokens"], 17);

    let days = home.ezcode(&["usage", "--json", "--days", "30"]).output()?;
    assert!(days.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&days.stdout)?["today"]["prompts"], 1);
    Ok(())
}

#[test]
fn usage_command_is_empty_without_a_log() -> Fallible {
    let home = Home::new("usage-empty")?;
    let output = home.ezcode(&["usage", "--json"]).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let value: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(value["today"]["total_tokens"], 0);
    assert_eq!(value["today"]["sessions"], 0);
    assert_eq!(value["today"]["prompts"], 0);
    assert_eq!(value["by_day"], serde_json::json!([]));
    assert_eq!(value["by_model"], serde_json::json!([]));
    Ok(())
}

#[test]
fn print_prompt_and_cwd_run_headlessly_and_keep_logs_on_stderr() -> Fallible {
    let home = Home::new("launch-cwd")?;
    let other = home.root.join("other");
    std::fs::create_dir_all(&other)?;
    std::fs::write(other.join("AGENTS.md"), "PROJECT INSTRUCTION")?;

    let (output, body) = answered(
        &home,
        &["-C", other.to_str().unwrap_or_default(), "--print", "--prompt", "hello"],
        "reply",
    )?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "reply\n");
    assert!(body.contains("PROJECT INSTRUCTION"), "{body}");
    assert!(body.contains("other"), "{body}");

    let (quiet, body) = answered(&home, &["--no-agents-md", "--prompt", "again"], "ok")?;
    assert!(quiet.status.success(), "{}", String::from_utf8_lossy(&quiet.stderr));
    assert!(!body.contains("PROJECT INSTRUCTION"), "{body}");
    Ok(())
}

#[test]
fn prompt_dash_reads_standard_input() -> Fallible {
    let home = Home::new("launch-stdin")?;
    let mut child = home
        .ezcode(&["-p", "-", "--print", "--no-session"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(b"from stdin\n")?;
    }
    let asked = home.model.asked()?;
    let body = asked.body.clone();
    asked.begin("answer")?.end("")?;
    let output = child.wait_with_output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "answer\n");
    assert!(body.contains("from stdin"), "{body}");
    Ok(())
}

#[test]
fn auto_approve_lets_a_headless_command_run() -> Fallible {
    let home = Home::new("launch-yolo")?;
    let child = home
        .ezcode(&["--yolo", "-p", "run it"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    home.model.asked()?.run("echo ok > made")?;
    let next = home.model.asked()?;
    next.begin("done")?.end("")?;
    let output = child.wait_with_output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "done\n");
    let made = std::fs::read_to_string(home.work().join("made"))?;
    assert_eq!(made.trim(), "ok");
    Ok(())
}

#[test]
fn continue_resumes_the_latest_session_and_logs_usage() -> Fallible {
    let home = Home::new("launch-continue")?;
    let (first, _) = answered(&home, &["-p", "first"], "one")?;
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let (second, body) = answered(&home, &["-c", "-p", "second"], "two")?;
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    assert_eq!(String::from_utf8_lossy(&second.stdout), "two\n");
    assert!(body.contains("first") && body.contains("second"), "{body}");
    let logs = std::fs::read_dir(home.root.join("state/ezcode/sessions"))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .count();
    assert_eq!(logs, 1);

    let usage = std::fs::read_to_string(home.root.join("data/ezcode/usage.jsonl"))?;
    let lines: Vec<Value> = usage
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect();
    assert_eq!(lines.len(), 2, "{usage}");
    for line in lines {
        assert_eq!(line["provider"], "lab");
        assert_eq!(line["model"], "scripted");
        assert!(line["timestamp"].as_str().is_some_and(|stamp| stamp.ends_with('Z')));
        assert!(line["session_id"].as_str().is_some_and(|id| id.starts_with("s-")));
    }

    let fresh = Home::new("launch-continue-empty")?;
    let (new_session, _) = answered(&fresh, &["--continue", "--prompt", "fresh"], "ok")?;
    assert!(
        new_session.status.success(),
        "{}",
        String::from_utf8_lossy(&new_session.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&new_session.stdout), "ok\n");
    Ok(())
}
