//! A turn while the keyring does not answer, as when it waits for its password.

use std::fs::{File, Permissions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use ez_tui::{SessionAction, UiUpdate};

use crate::prompt;
use crate::support::{Fallible, Home, Window};

/// Puts a `secret-tool` in front of the system's own. It answers with what is written to the pipe, once that
/// is closed.
fn silent_keyring(home: &Home) -> Fallible<File> {
    let (pipe, tool) = (home.root.join("pipe"), home.root.join("bin/secret-tool"));
    assert!(Command::new("mkfifo").arg(&pipe).status()?.success());
    std::fs::write(&tool, format!("#!/bin/sh\nexec cat '{}'\n", pipe.display()))?;
    std::fs::set_permissions(&tool, Permissions::from_mode(0o755))?;
    // Opened both ways, since opening one end alone waits for the other.
    Ok(File::options().read(true).write(true).open(pipe)?)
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
