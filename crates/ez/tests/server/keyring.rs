//! A turn while the keyring does not answer, as when it waits for its password.

use std::fs::{File, Permissions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use ez_protocol::{Event, SessionAction, UiAction, UiUpdate};

use crate::prompt;
use crate::support::{Fallible, Home, Window};

/// Puts a `secret-tool` in front of the system's own. It answers with what is written to the pipe, once that
/// is closed.
fn silent_keyring(home: &Home) -> Fallible<File> {
    let (pipe, tool) = (home.root.join("pipe"), home.root.join("bin/secret-tool"));
    assert!(Command::new("mkfifo").arg(&pipe).status()?.success());
    std::fs::write(&tool, format!("#!/bin/sh\nexec cat '{}'\n", pipe.display()))?;
    std::fs::set_permissions(&tool, Permissions::from_mode(0o755))?;
    note_key(home, "lab")?;
    // Opened both ways, since opening one end alone waits for the other.
    Ok(File::options().read(true).write(true).open(pipe)?)
}

/// A keyring that knows one key, and notes which accounts it was asked for.
fn open_keyring(home: &Home) -> Fallible {
    let (tool, asked) = (home.root.join("bin/secret-tool"), home.root.join("asked"));
    std::fs::write(
        &tool,
        format!("#!/bin/sh\necho \"$5\" >> '{}'\necho a-key\n", asked.display()),
    )?;
    std::fs::set_permissions(&tool, Permissions::from_mode(0o755))?;
    note_key(home, "lab")
}

/// Notes that this provider's key is in the keyring, as saving it does.
fn note_key(home: &Home, provider: &str) -> Fallible {
    std::fs::create_dir_all(home.root.join("state/ezcode"))?;
    Ok(std::fs::write(
        home.root.join("state/ezcode/saved-keys"),
        format!("{provider}\n"),
    )?)
}

fn is_told_to_wait(window: &Window) -> Fallible {
    window.until(|update| match update {
        UiUpdate::Toast { text, .. } => text.contains("waiting for the OS keychain").then_some(()),
        _ => None,
    })
}

#[test]
fn a_turn_that_waits_for_the_keyring_can_be_stopped() -> Fallible {
    let home = Home::new("keyring-stop")?;
    let _pipe = silent_keyring(&home)?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("hello"))?;
    is_told_to_wait(&window)?;
    window.tell("s-1", SessionAction::Cancel)?;
    window.until(|update| match update {
        UiUpdate::GiveBack(_, text) => (text == "hello").then_some(()),
        _ => None,
    })
}

#[test]
fn a_session_listens_while_the_keyring_waits_and_goes_on_when_it_answers() -> Fallible {
    let home = Home::new("keyring-late")?;
    let mut pipe = silent_keyring(&home)?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("hello"))?;
    is_told_to_wait(&window)?;
    window.tell("s-1", SessionAction::Queue("then this".to_owned()))?;
    window.until(|update| matches!(update, UiUpdate::Queue(..)).then_some(()))?;
    pipe.write_all(b"a-key")?;
    drop(pipe);
    home.model.asked()?.begin("done")?.end("")?;
    window.hears("done")
}

#[test]
fn a_server_nearby_that_wants_its_saved_key_lists_its_models() -> Fallible {
    let home = Home::new("keyring-list")?;
    open_keyring(&home)?;
    let _server = home.server()?;
    let window = home.window()?;
    // The window is only told that there is a new list, and reads it from this file.
    let list = home.root.join("cache/ezcode/local.json");
    window.until(|update| {
        matches!(update, UiUpdate::Models(_))
            .then(|| std::fs::read_to_string(&list).is_ok_and(|text| text.contains("behind-a-key")))
            .filter(|found| *found)
    })?;
    Ok(())
}

#[test]
fn a_server_nearby_that_needs_no_key_is_not_looked_up() -> Fallible {
    let home = Home::new("keyring-none")?;
    open_keyring(&home)?;
    let mut config = home.config();
    let at = |address: &str| ez_protocol::ProviderConfig {
        base_url: Some(address.to_owned()),
        ..ez_protocol::ProviderConfig::default()
    };
    // Nothing answers here, so nothing asks for a key.
    config.providers.insert("quiet".to_owned(), at("http://127.0.0.1:9/v1"));
    std::fs::write(
        home.root.join("config/ezcode/config.jsonc"),
        serde_json::to_vec(&config)?,
    )?;
    let _server = home.server()?;
    let window = home.window_with(&config)?;
    let list = home.root.join("cache/ezcode/local.json");
    window.until(|update| {
        matches!(update, UiUpdate::Models(_))
            .then(|| std::fs::read_to_string(&list).is_ok_and(|text| text.contains("behind-a-key")))
            .filter(|found| *found)
    })?;
    assert_eq!(std::fs::read_to_string(home.root.join("asked"))?, "lab\n");
    Ok(())
}

/// Sends a message to a server nearby that does not answer, and returns the accounts the keyring was asked for.
fn asked_for_a_turn(home: &Home, with_key: &str) -> Fallible<String> {
    open_keyring(home)?;
    note_key(home, with_key)?;
    let mut config = home.config();
    config.provider = "quiet".to_owned();
    config.base_url = Some("http://127.0.0.1:9/v1".to_owned());
    std::fs::write(
        home.root.join("config/ezcode/config.jsonc"),
        serde_json::to_vec(&config)?,
    )?;
    let _server = home.server()?;
    let mut window = home.window_with(&config)?;
    window.tell("s-1", prompt("hello"))?;
    window.until(|update| match update {
        UiUpdate::Event(Event::SessionError { .. }) => Some(()),
        _ => None,
    })?;
    Ok(std::fs::read_to_string(home.root.join("asked")).unwrap_or_default())
}

#[test]
fn a_turn_asks_the_keyring_for_a_server_nearby_only_when_it_has_a_key() -> Fallible {
    let home = Home::new("keyring-turn-none")?;
    assert!(!asked_for_a_turn(&home, "lab")?.contains("quiet"));

    let home = Home::new("keyring-turn-saved")?;
    assert!(asked_for_a_turn(&home, "quiet")?.contains("quiet"));
    Ok(())
}

#[test]
fn a_key_from_a_window_is_kept_and_its_provider_can_be_used() -> Fallible {
    let home = Home::new("keyring-save")?;
    let (tool, kept) = (home.root.join("bin/secret-tool"), home.root.join("kept"));
    std::fs::write(&tool, format!("#!/bin/sh\ncat > '{}'\n", kept.display()))?;
    std::fs::set_permissions(&tool, Permissions::from_mode(0o755))?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.act(&UiAction::SaveKey {
        provider: "acme".to_owned(),
        key: "a-new-key".to_owned(),
    })?;
    window.until(|update| match update {
        UiUpdate::KeySaved { provider, failed } => (provider == "acme" && failed.is_none()).then_some(()),
        _ => None,
    })?;
    assert_eq!(std::fs::read_to_string(kept)?, "a-new-key");
    let noted = std::fs::read_to_string(home.root.join("state/ezcode/saved-keys"))?;
    assert!(noted.lines().any(|line| line == "acme"));
    Ok(())
}
