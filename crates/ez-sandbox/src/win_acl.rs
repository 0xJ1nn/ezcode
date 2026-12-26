//! Closing a folder to other users on Windows.

use std::path::Path;
use std::process::{Command, Stdio};

fn current_sid() -> Option<String> {
    let output = Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let sid = text.split(',').nth(1)?.trim().trim_matches('"').to_owned();
    sid.starts_with("S-").then_some(sid)
}

/// Removes inherited access and grants the current user, SYSTEM and Administrators full control.
pub fn restrict_to_current_user(path: &Path) -> bool {
    let Some(sid) = current_sid() else {
        return false;
    };
    let user = format!("*{sid}:(OI)(CI)F");
    let status = Command::new("icacls")
        .arg(path)
        .args(["/inheritance:r", "/grant:r"])
        .arg(user)
        .args(["/grant:r", "*S-1-5-18:(OI)(CI)F", "/grant:r", "*S-1-5-32-544:(OI)(CI)F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    status.is_ok_and(|status| status.success())
}
