//! Starting the browser that is on this computer, with an empty profile, and ending it with all it left.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Where Chrome and Chromium are on macOS.
const APPS: [&str; 2] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
];
/// What they are called on Linux.
const NAMES: [&str; 4] = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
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
/// How long the browser and the shell may take for that.
const END_WAIT: Duration = Duration::from_secs(5);

/// A running browser. It ends when its pipes close.
#[derive(Debug)]
pub(crate) struct Chrome {
    /// The shell around it, which leads the group of its programs.
    shell: Child,
    profile: PathBuf,
}

/// The browser to use: the one named, or the first found in the usual places.
pub(crate) fn find(named: Option<&Path>) -> Result<PathBuf, String> {
    if cfg!(windows) {
        return Err("the browser cannot be used on Windows yet".to_owned());
    }
    if let Some(path) = named {
        return match path.is_file() {
            true => Ok(path.to_path_buf()),
            false => Err(format!("there is no program {}, which --browser names", path.display())),
        };
    }
    let folders = std::env::var_os("PATH").unwrap_or_default();
    let on_path = std::env::split_paths(&folders).flat_map(|folder| NAMES.map(|name| folder.join(name)));
    let mut places = APPS.map(PathBuf::from).into_iter().chain(on_path);
    let found = places.find(|path| path.is_file());
    found.ok_or_else(|| "no Chrome or Chromium was found; name one with --browser".to_owned())
}

impl Chrome {
    /// Starts it without a window, and gives its two pipes.
    pub(crate) fn start(program: &Path) -> std::io::Result<(Self, ChildStdin, ChildStdout)> {
        let profile = new_profile()?;
        let mut command = Command::new("/bin/sh");
        // In a group of its own, so that whoever ends the group of the driver leaves the shell its last work.
        #[cfg(unix)]
        command.process_group(0);
        let mut shell = command
            .env("EZ_BROWSER_PROFILE", &profile)
            .args(["-c", RUN])
            .arg(program)
            .args(["--remote-debugging-pipe", "--headless=new", "--no-first-run"])
            .args(["--no-default-browser-check", "--disable-background-networking"])
            // The passwords and keys this computer keeps for the user are none of its business.
            .args(["--password-store=basic", "--use-mock-keychain"])
            .arg("about:blank")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .inspect_err(|_| {
                let _ = std::fs::remove_dir(&profile);
            })?;
        let pipes = shell.stdin.take().zip(shell.stdout.take());
        let (input, output) = pipes.ok_or_else(|| std::io::Error::other("the browser has no pipes"))?;
        Ok((Self { shell, profile }, input, output))
    }

    /// Waits until it has ended and put its things away, and ends it when it hangs.
    pub(crate) async fn end(mut self) {
        if tokio::time::timeout(END_WAIT, self.shell.wait()).await.is_ok() {
            return;
        }
        #[cfg(unix)]
        if let Some(group) = self
            .shell
            .id()
            .and_then(|id| rustix::process::Pid::from_raw(id.cast_signed()))
        {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        let _ = self.shell.wait().await;
        let _ = tokio::fs::remove_dir_all(&self.profile).await;
    }
}

/// Makes an empty folder that only this user can read.
fn new_profile() -> std::io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("ez-browser-{}-{number}", std::process::id()));
    let mut folder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    // Refuses one that is there, which someone else could have prepared.
    folder.create(&path)?;
    Ok(path)
}
