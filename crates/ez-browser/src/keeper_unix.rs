//! The process around the browser on macOS and Linux: a shell, which hands over the pipes and deletes the profile.

use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::{Child, Command};

use crate::chrome::ARGUMENTS;

/// Where Chrome and Chromium are on macOS.
const APPS: [&str; 2] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
];
/// What they are called on Linux.
pub(crate) const NAMES: [&str; 4] = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
/// The browser reads commands from pipe 3 and answers on pipe 4. No port is open, so nothing else can connect.
///
/// The browser ends when the pipes close. The shell then deletes the profile, also when the driver was killed. Parts of
/// the browser may still write for a moment, so it tries for two seconds.
const RUN: &str = r#"
"$0" "$@" "--user-data-dir=$EZ_BROWSER_PROFILE" 3<&0 4>&1 </dev/null >/dev/null 2>&1
for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
  rm -rf "$EZ_BROWSER_PROFILE" && break
  sleep 0.1
done"#;

pub(crate) fn usual_places() -> Vec<PathBuf> {
    APPS.map(PathBuf::from).to_vec()
}

/// Starts the browser with a new folder for its profile that only this user can read.
pub(crate) fn start(program: &Path, profile: &Path) -> std::io::Result<Child> {
    // Refuses one that is there, which someone else could have prepared.
    std::fs::DirBuilder::new().mode(0o700).create(profile)?;
    Command::new("/bin/sh")
        // In a group of its own, so that whoever ends the group of the driver leaves the shell its last work.
        .process_group(0)
        .env("EZ_BROWSER_PROFILE", profile)
        .args(["-c", RUN])
        .arg(program)
        .args(ARGUMENTS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .inspect_err(|_| {
            let _ = std::fs::remove_dir(profile);
        })
}

/// Ends the shell and everything it started.
pub(crate) async fn kill(id: u32) {
    if let Some(group) = rustix::process::Pid::from_raw(id.cast_signed()) {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
}
