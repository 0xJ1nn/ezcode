//! Resuming a session in the terminal UI with flags from the command line.

use std::process::Stdio;

use crate::screen::{Terminal, this};
use crate::support::{Fallible, Home};

fn saved_session(home: &Home, prompt: &str) -> Fallible<String> {
    let child = home
        .ez(&["--json", prompt])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let asked = home.model.asked()?;
    asked.begin("one")?.end("")?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!("headless failed: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    std::fs::read_dir(home.root.join("state/ezcode/sessions"))?
        .flatten()
        .find_map(|entry| {
            let path = entry.path();
            (path.extension().is_some_and(|kind| kind == "jsonl"))
                .then(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
                .flatten()
        })
        .ok_or_else(|| "no saved session".into())
}

#[test]
fn resuming_with_a_model_switches_the_session_in_the_terminal() -> Fallible {
    let home = Home::new("resume-model-ui")?;
    let id = saved_session(&home, "first")?;
    let mut terminal = Terminal::open_with(
        &home,
        this(),
        &["-r", &id, "--model", "lab/flag-model"],
        &[],
        "flag-model",
    )?;
    terminal.send("again")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("\"model\":\"flag-model\""), "{}", asked.body);
    asked.begin("two")?.end("")?;
    terminal.shows("two")?;
    terminal.close()
}

#[test]
fn resuming_with_an_address_applies_it_to_the_sessions_provider() -> Fallible {
    let home = Home::new("resume-address-ui")?;
    let id = saved_session(&home, "first")?;
    let config = serde_json::json!({
        "onboarded": true,
        "provider": "other",
        "model": "x",
        "permissions": { "mode": "build" },
    });
    std::fs::write(
        home.root.join("config/ezcode/config.jsonc"),
        serde_json::to_vec(&config)?,
    )?;
    let address = home.model.address.clone();
    let mut terminal = Terminal::open_with(
        &home,
        this(),
        &["-r", &id, "--base-url", &address, "--key-env", "RESUME_KEY"],
        &[("RESUME_KEY", "resume-secret")],
        "scripted",
    )?;
    terminal.send("again")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("\"model\":\"scripted\""), "{}", asked.body);
    asked.begin("two")?.end("")?;
    terminal.shows("two")?;
    terminal.close()
}

#[test]
fn the_app_opens_with_a_message_and_goes_on() -> Fallible {
    let home = Home::new("first-message")?;
    let mut terminal = Terminal::open_with(&home, this(), &["-i", "fix the cart"], &[], "fix the cart")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("fix the cart"), "{}", asked.body);
    asked.begin("one")?.end("")?;
    terminal.shows("one")?;
    terminal.send("again")?;
    home.model.asked()?.begin("two")?.end("")?;
    terminal.shows("two")?;
    terminal.close()
}

#[test]
fn a_resumed_session_gets_the_message() -> Fallible {
    let home = Home::new("resume-message-ui")?;
    let id = saved_session(&home, "first")?;
    let mut terminal = Terminal::open_with(&home, this(), &["-r", &id, "-i", "and the docs"], &[], "and the docs")?;
    let asked = home.model.asked()?;
    assert!(
        asked.body.contains("first") && asked.body.contains("and the docs"),
        "{}",
        asked.body
    );
    asked.begin("two")?.end("")?;
    terminal.shows("two")?;
    terminal.close()
}
