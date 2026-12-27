//! The system clipboard, through the system's own tool. Not every terminal passes text on to it.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
const TOOLS: [(&str, &[&str]); 3] = [
    ("pbcopy", &[]),
    ("wl-copy", &[]),
    ("xclip", &["-selection", "clipboard"]),
];

/// Copies `text` with the first tool that is installed.
pub(crate) fn copy(text: &str) {
    #[cfg(windows)]
    {
        copy_windows(text);
    }
    #[cfg(unix)]
    {
        for (tool, args) in TOOLS {
            let mut copier = Command::new(tool);
            copier
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            // On X11 the tool stays to hold what was copied. The end of a terminal ends the whole group of ez.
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
    #[cfg(not(any(unix, windows)))]
    let _ = text;
}

/// PowerShell in a console nobody sees, so that it leaves the terminal as it is.
#[cfg(windows)]
fn powershell(script: &str) -> Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new("powershell.exe");
    command.args(["-STA", "-NoProfile", "-NonInteractive", "-Command", script]);
    std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    command
}

#[cfg(windows)]
fn copy_windows(text: &str) {
    // Read as UTF-8: by itself PowerShell takes the code page of the system, which has no room for most letters.
    const SCRIPT: &str = "$in=[IO.StreamReader]::new([Console]::OpenStandardInput(),[Text.UTF8Encoding]::new($false)); \
        Set-Clipboard -Value $in.ReadToEnd()";
    let Ok(mut child) = powershell(SCRIPT)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(text.as_bytes());
    }
    let _ = child.wait();
}

/// Writes the image to the file it is given.
#[cfg(unix)]
const SAVE_PNG: &str = "on run argv
set pngData to the clipboard as «class PNGf»
set out to open for access (POSIX file (item 1 of argv)) with write permission
write pngData to out
close access out
end run";

/// The tools that print the image instead.
#[cfg(unix)]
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
    #[cfg(unix)]
    {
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
    #[cfg(windows)]
    {
        drop(file);
        const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $img=[System.Windows.Forms.Clipboard]::GetImage(); if ($null -eq $img) { exit 1 }; $img.Save($env:EZ_CLIPBOARD_PNG,[System.Drawing.Imaging.ImageFormat]::Png)";
        let saved = powershell(SCRIPT)
            .env("EZ_CLIPBOARD_PNG", path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        saved && std::fs::metadata(path).is_ok_and(|data| data.len() > 0)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, file);
        false
    }
}

/// A new file that only the user can read, since the clipboard is private.
fn private_file(path: &Path) -> Option<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).ok()
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn an_image_on_the_clipboard_is_saved_to_a_png() {
        let set = "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $bmp = New-Object System.Drawing.Bitmap 8, 8; $g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::Red); $g.Dispose(); [System.Windows.Forms.Clipboard]::SetImage($bmp)";
        let Ok(status) = powershell(set).status() else {
            return;
        };
        if !status.success() {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ez-clipboard-test-{}-{now}.png", std::process::id()));
        let saved = write_image(&path);
        let bytes = std::fs::read(&path).unwrap_or_default();
        let _ = powershell("Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Clipboard]::Clear()")
            .status();
        let _ = std::fs::remove_file(&path);
        assert!(saved, "the clipboard image was not saved");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "the saved file is not a PNG");
    }
}
