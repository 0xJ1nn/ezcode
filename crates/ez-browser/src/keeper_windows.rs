//! The process around the browser on Windows: `ez` once more, which hands over the pipes and deletes the profile.

use std::os::windows::io::{AsRawHandle as _, RawHandle};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};

use crate::chrome::ARGUMENTS;

/// Windows' `CREATE_NO_WINDOW` and `CREATE_NEW_PROCESS_GROUP`: no console flashes up, and Ctrl+C in the terminal of
/// the driver leaves the keeper its last work.
const APART: u32 = 0x0800_0000 | 0x0000_0200;
/// Where Chrome and Chromium are below the folders for programs.
const APPS: [&str; 2] = [
    r"Google\Chrome\Application\chrome.exe",
    r"Chromium\Application\chrome.exe",
];
/// What they are called on the search path.
pub(crate) const NAMES: [&str; 2] = ["chrome.exe", "chromium.exe"];
/// How often the profile is tried to be deleted, and the time between. Parts of the browser hold it for a moment.
const TRIES: u32 = 20;
const PACE: Duration = Duration::from_millis(100);

pub(crate) fn usual_places() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|folder| APPS.map(|app| Path::new(&folder).join(app)))
        .collect()
}

/// Starts this program again to keep the browser.
pub(crate) fn start(program: &Path, profile: &Path) -> std::io::Result<Child> {
    Command::new(std::env::current_exe()?)
        .args(["browser", "keep"])
        .arg(program)
        .arg(profile)
        .creation_flags(APART)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

/// Runs the browser on the input and output of this process until it ends, then deletes its profile.
///
/// The browser ends when the pipes close, so this also happens when the driver was killed.
pub fn keep(program: &Path, profile: &Path) -> std::io::Result<()> {
    // Refuses one that is there, so nothing else is ever deleted.
    std::fs::create_dir(profile)?;
    // A process started here inherits both under the same numbers. No port is open, so nothing else can connect.
    let (input, output) = (std::io::stdin(), std::io::stdout());
    let pipes = [input.as_raw_handle(), output.as_raw_handle()].map(RawHandle::addr);
    let ended = std::process::Command::new(program)
        .args(ARGUMENTS)
        .arg(format!("--remote-debugging-io-pipes={},{}", pipes[0], pipes[1]))
        .arg(format!("--user-data-dir={}", profile.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    for _ in 0..TRIES {
        if std::fs::remove_dir_all(profile).is_ok() {
            break;
        }
        std::thread::sleep(PACE);
    }
    ended.map(|_| ())
}

/// Ends the keeper and everything it started.
pub(crate) async fn kill(id: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &id.to_string(), "/T", "/F"])
        .creation_flags(APART)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}
