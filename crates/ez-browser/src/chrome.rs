//! Starting the browser that is on this computer, with an empty profile, and ending it with all it left.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tokio::process::{Child, ChildStdin, ChildStdout};

use crate::keeper;

/// What the browser is told besides its profile and its pipes.
pub(crate) const ARGUMENTS: [&str; 8] = [
    "--remote-debugging-pipe",
    "--headless=new",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    // The passwords and keys this computer keeps for the user are none of its business.
    "--password-store=basic",
    "--use-mock-keychain",
    "about:blank",
];
/// How long the browser and its keeper may take to end and to delete the profile.
const END_WAIT: Duration = Duration::from_secs(5);

/// A running browser. It ends when its pipes close.
#[derive(Debug)]
pub(crate) struct Chrome {
    /// The process around it, which deletes the profile once the browser has ended.
    keeper: Child,
    profile: PathBuf,
}

/// The browser to use: the one named, or the first found in the usual places.
pub(crate) fn find(named: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = named {
        return match path.is_file() {
            true => Ok(path.to_path_buf()),
            false => Err(format!("there is no program {}, which --browser names", path.display())),
        };
    }
    let folders = std::env::var_os("PATH").unwrap_or_default();
    let on_path = std::env::split_paths(&folders).flat_map(|folder| keeper::NAMES.map(|name| folder.join(name)));
    let found = keeper::usual_places()
        .into_iter()
        .chain(on_path)
        .find(|path| path.is_file());
    found.ok_or_else(|| "no Chrome or Chromium was found; name one with --browser".to_owned())
}

impl Chrome {
    /// Starts it without a window, and gives its two pipes.
    pub(crate) fn start(program: &Path) -> std::io::Result<(Self, ChildStdin, ChildStdout)> {
        let profile = new_path();
        let mut keeper = keeper::start(program, &profile)?;
        let pipes = keeper.stdin.take().zip(keeper.stdout.take());
        let (input, output) = pipes.ok_or_else(|| std::io::Error::other("the browser has no pipes"))?;
        Ok((Self { keeper, profile }, input, output))
    }

    /// Waits until it has ended and put its things away, and ends it when it hangs.
    pub(crate) async fn end(mut self) {
        if tokio::time::timeout(END_WAIT, self.keeper.wait()).await.is_ok() {
            return;
        }
        if let Some(id) = self.keeper.id() {
            keeper::kill(id).await;
        }
        let _ = self.keeper.wait().await;
        let _ = tokio::fs::remove_dir_all(&self.profile).await;
    }
}

/// A folder for a profile that is not there yet.
fn new_path() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ez-browser-{}-{number}", std::process::id()))
}
