//! The system clipboard, through the system's own tool. Not every terminal passes text on to it.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const TOOLS: [(&str, &[&str]); 3] = [
    ("pbcopy", &[]),
    ("wl-copy", &[]),
    ("xclip", &["-selection", "clipboard"]),
];

/// Copies `text` with the first tool that is installed.
pub(crate) fn copy(text: &str) {
    for (tool, args) in TOOLS {
        let mut copier = Command::new(tool);
        copier
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // On X11 the tool stays to hold what was copied. The end of a terminal ends the whole group of ez.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut copier, 0);
        let Ok(mut child) = copier.spawn() else {
            continue;
        };
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(text.as_bytes());
        }
        if child.wait().is_ok_and(|status| status.success()) {
            return;
        }
    }
}

/// Writes the image to the file it is given.
const SAVE_PNG: &str = "on run argv
set pngData to the clipboard as «class PNGf»
set out to open for access (POSIX file (item 1 of argv)) with write permission
write pngData to out
close access out
end run";

/// The tools that print the image instead.
const PRINT_PNG: [(&str, &[&str]); 2] = [
    ("wl-paste", &["--type", "image/png"]),
    ("xclip", &["-selection", "clipboard", "-t", "image/png", "-o"]),
];

/// Saves the image on the clipboard to a temporary file. `None` when there is none.
pub(crate) fn save_image() -> Option<PathBuf> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis();
    let path = std::env::temp_dir().join(format!("ez-{now}.png"));
    if write_image(&path) {
        return Some(path);
    }
    let _ = std::fs::remove_file(&path);
    None
}

fn write_image(path: &Path) -> bool {
    let Some(file) = private_file(path) else {
        return false;
    };
    let mut osascript = Command::new("osascript");
    osascript.args(["-e", SAVE_PNG]).arg(path).stdout(Stdio::null());
    let mut tools = vec![osascript];
    for (tool, args) in PRINT_PNG {
        let Ok(out) = file.try_clone() else {
            return false;
        };
        let mut printer = Command::new(tool);
        printer.args(args).stdout(out);
        tools.push(printer);
    }
    let saves = |tool: &mut Command| tool.stdin(Stdio::null()).stderr(Stdio::null()).status();
    let saved = tools
        .iter_mut()
        .any(|tool| saves(tool).is_ok_and(|status| status.success()));
    saved && file.metadata().is_ok_and(|data| data.len() > 0)
}

/// A new file that only the user can read, since the clipboard is private.
fn private_file(path: &Path) -> Option<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).ok()
}
