//! Print and JSON mode, as separate processes see it.

#[allow(dead_code)]
#[path = "server/support.rs"]
mod support;

use std::process::{Output, Stdio};

use serde_json::Value;
use support::{Fallible, Home};

fn answered(home: &Home, args: &[&str], text: &str) -> Fallible<(Output, String)> {
    let child = home.ez(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let asked = home.model.asked()?;
    let body = asked.body.clone();
    asked.begin(text)?.end("")?;
    Ok((child.wait_with_output()?, body))
}

#[cfg(unix)]
fn interrupt(pid: u32) -> Fallible {
    let status = std::process::Command::new("/bin/kill")
        .args(["-INT", &pid.to_string()])
        .status()?;
    if !status.success() {
        return Err(format!("kill -INT {pid} failed").into());
    }
    Ok(())
}

#[test]
fn resume_continues_a_saved_session_in_print_and_json_modes() -> Fallible {
    let home = Home::new("headless-resume")?;
    let (first, _) = answered(&home, &["--json", "first"], "one")?;
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let started = String::from_utf8_lossy(&first.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["type"] == "session.started")
        .ok_or("no session.started")?;
    let id = started["session_id"].as_str().ok_or("no session id")?.to_owned();

    let (printed, body) = answered(&home, &["-p", "second", "-r", &id], "two")?;
    assert!(printed.status.success(), "{}", String::from_utf8_lossy(&printed.stderr));
    assert_eq!(String::from_utf8_lossy(&printed.stdout), "two\n");
    assert!(body.contains("first") && body.contains("second"), "{body}");

    let (events, body) = answered(&home, &["-r", &id, "--json", "third"], "three")?;
    assert!(events.status.success(), "{}", String::from_utf8_lossy(&events.stderr));
    assert!(body.contains("second") && body.contains("third"), "{body}");
    let events = String::from_utf8_lossy(&events.stdout);
    assert!(events.contains("third"), "{events}");
    assert!(!events.contains("\"type\":\"session.started\""), "{events}");
    let logs = std::fs::read_dir(home.root.join("state/ezcode/sessions"))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .count();
    assert_eq!(logs, 1);
    Ok(())
}

#[test]
fn command_line_model_wins_over_a_saved_session() -> Fallible {
    let home = Home::new("headless-model-flag")?;
    let (first, _) = answered(&home, &["--json", "first"], "one")?;
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let started = String::from_utf8_lossy(&first.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["type"] == "session.started")
        .ok_or("no session.started")?;
    let id = started["session_id"].as_str().ok_or("no session id")?.to_owned();

    let child = home
        .ez(&[
            "-r",
            &id,
            "--model",
            "lab/flag-model",
            "--effort",
            "high",
            "--mode",
            "bypass",
            "--json",
            "second",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let asked = home.model.asked()?;
    let body = asked.body.clone();
    asked.begin("two")?.end("")?;
    let output = child.wait_with_output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(body.contains("\"model\":\"flag-model\""), "{body}");
    let events = String::from_utf8_lossy(&output.stdout);
    assert!(events.contains("\"type\":\"model.switched\""), "{events}");
    Ok(())
}

#[test]
fn a_failed_model_override_leaves_a_resumed_session_on_its_model() -> Fallible {
    let home = Home::new("headless-model-fail")?;
    let (first, _) = answered(&home, &["--json", "first"], "one")?;
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let started = String::from_utf8_lossy(&first.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["type"] == "session.started")
        .ok_or("no session.started")?;
    let id = started["session_id"].as_str().ok_or("no session id")?;
    let log = home.root.join(format!("state/ezcode/sessions/{id}.jsonl"));
    let before = std::fs::read_to_string(&log)?;

    let output = home
        .ez(&["-r", id, "--model", "nowhere/model", "--json", "second"])
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("does not know where nowhere is"), "{err}");
    let after = std::fs::read_to_string(&log)?;
    assert_eq!(after, before, "a failed model override must not change the log");
    assert!(!after.contains("nowhere/model"));
    assert!(home.model.asked_nothing());
    Ok(())
}

#[test]
fn resume_says_when_a_session_does_not_exist() -> Fallible {
    let home = Home::new("headless-missing")?;
    let output = home.ez(&["-r", "s-missing", "-p", "hello"]).output()?;
    assert_eq!(output.status.code(), Some(1));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("there is no session `s-missing`"), "{err}");
    assert!(home.model.asked_nothing());
    Ok(())
}

#[cfg(unix)]
#[test]
fn ctrl_c_stops_the_turn_writes_events_and_exits_130() -> Fallible {
    let home = Home::new("headless-ctrlc")?;
    let child = home
        .ez(&["--json", "stop me"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let reply = home.model.asked()?.begin("thinking ")?;
    interrupt(child.id())?;
    let output = child.wait_with_output()?;
    assert_eq!(
        output.status.code(),
        Some(130),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let events = String::from_utf8_lossy(&output.stdout);
    assert!(events.contains("\"type\":\"turn.stopped\""), "{events}");
    let started = events
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["type"] == "session.started")
        .ok_or("no session.started")?;
    let id = started["session_id"].as_str().ok_or("no session id")?;
    let log = std::fs::read_to_string(home.root.join(format!("state/ezcode/sessions/{id}.jsonl")))?;
    assert!(log.contains("\"type\":\"turn.stopped\""), "{log}");
    drop(reply);
    Ok(())
}

#[cfg(unix)]
#[test]
fn ctrl_c_before_the_model_is_asked_exits_130() -> Fallible {
    let home = Home::new("headless-ctrlc-early")?;
    let mut child = home
        .ez(&["--json", "stop me"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    use std::io::BufRead;
    let mut events = std::io::BufReader::new(child.stdout.take().ok_or("no stdout")?);
    let mut first = String::new();
    events.read_line(&mut first)?;
    assert!(first.contains("session.started"), "{first}");
    interrupt(child.id())?;
    let output = child.wait_with_output()?;
    assert_eq!(
        output.status.code(),
        Some(130),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_second_ctrl_c_ends_at_once() -> Fallible {
    let home = Home::new("headless-ctrlc-twice")?;
    let child = home
        .ez(&["-p", "stop me"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let reply = home.model.asked()?.begin("thinking ")?;
    interrupt(child.id())?;
    interrupt(child.id())?;
    let output = child.wait_with_output()?;
    assert_eq!(
        output.status.code(),
        Some(130),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    drop(reply);
    Ok(())
}

#[test]
fn headless_effort_says_when_the_model_has_no_levels() -> Fallible {
    let home = Home::new("headless-level-none")?;
    let (printed, _) = answered(&home, &["-p", "--effort", "high", "hi"], "ok")?;
    assert!(printed.status.success(), "{}", String::from_utf8_lossy(&printed.stderr));
    assert_eq!(String::from_utf8_lossy(&printed.stdout), "ok\n");
    let err = String::from_utf8_lossy(&printed.stderr);
    assert!(
        err.contains("effort not changed") && err.contains("scripted has no effort levels"),
        "{err}"
    );
    let (events, _) = answered(&home, &["--json", "--effort", "high", "hi"], "ok")?;
    assert!(events.status.success(), "{}", String::from_utf8_lossy(&events.stderr));
    assert!(
        !String::from_utf8_lossy(&events.stderr).contains("effort"),
        "{}",
        String::from_utf8_lossy(&events.stderr)
    );
    let out = String::from_utf8_lossy(&events.stdout);
    assert!(out.lines().all(|line| line.starts_with('{')), "{out}");
    assert!(!out.contains("effort"), "{out}");
    Ok(())
}

#[test]
fn headless_effort_says_when_the_model_takes_another_level() -> Fallible {
    let home = Home::new("headless-level-next")?;
    let catalog = serde_json::json!({
        "models": [{
            "provider": "lab",
            "id": "scripted",
            "label": "Scripted",
            "context_window": 128000,
            "local": false,
            "supports_tools": true,
            "thinks": { "levels": ["low", "high", "max"], "can_stop": false, "budget": false }
        }],
        "providers": []
    });
    std::fs::write(
        home.root.join("cache/ezcode/catalog-7.json"),
        serde_json::to_vec(&catalog)?,
    )?;
    let (printed, _) = answered(&home, &["-p", "--effort", "medium", "hi"], "ok")?;
    assert!(printed.status.success(), "{}", String::from_utf8_lossy(&printed.stderr));
    assert_eq!(String::from_utf8_lossy(&printed.stdout), "ok\n");
    let err = String::from_utf8_lossy(&printed.stderr);
    assert!(err.contains("scripted thinks at high"), "{err}");
    Ok(())
}

#[test]
fn a_command_of_the_project_opens_by_its_name() -> Fallible {
    let home = Home::new("headless-command")?;
    let commands = home.work().join(".ez/commands");
    std::fs::create_dir_all(&commands)?;
    std::fs::write(commands.join("review.md"), "Look for $ARGUMENTS in the diff.\n")?;
    let (printed, body) = answered(&home, &["-p", "/review slow loops"], "none")?;
    assert!(printed.status.success(), "{}", String::from_utf8_lossy(&printed.stderr));
    assert!(body.contains("Look for slow loops in the diff."), "{body}");
    let (_, body) = answered(&home, &["-p", "/usr/bin is full"], "yes")?;
    assert!(body.contains("/usr/bin is full"), "{body}");
    Ok(())
}

#[test]
fn plan_mode_prints_the_plan_and_changes_nothing() -> Fallible {
    let home = Home::new("headless-plan")?;
    let start = || {
        let args = ["-p", "--mode", "plan", "leave a note"];
        home.ez(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
    };
    let child = start()?;
    home.model.asked()?.run("echo hello > note.txt")?;
    let refused = home.model.asked()?;
    assert!(refused.body.contains("Plan mode changes nothing"), "{}", refused.body);
    refused.begin("I would ")?.end("write it.")?;
    assert_eq!(
        String::from_utf8(child.wait_with_output()?.stdout)?,
        "I would write it.\n"
    );

    let child = start()?;
    let steps = serde_json::json!([{ "text": "Write the note", "file": "note.txt" }]);
    let plan = serde_json::json!({ "say": "There is no note yet.", "steps": steps, "check": "cat note.txt" });
    home.model.asked()?.call("plan", &plan)?;
    let output = child.wait_with_output()?;
    let printed = "There is no note yet.\n\n1. Write the note (note.txt)\n\nChecked by: cat note.txt\n";
    assert_eq!(String::from_utf8(output.stdout)?, printed);
    assert!(output.status.success());
    assert!(!home.work().join("note.txt").exists());
    Ok(())
}
