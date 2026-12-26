---
id: EZ-035
title: Windows clipboard, browser, timezone and private folders
milestone: M1
crate: ez
status: done
size: M
depends_on: [EZ-031]
---

## Goal

On Windows, copies and pasted images use the system clipboard, opening a page uses the default browser, the clock shows the computer's local time zone, and session and shell-output folders are closed to other users.

## Files

- `crates/ez/src/clipboard.rs`: change. Copy text with PowerShell `Set-Clipboard` and save a clipboard image as PNG.
- `crates/ez/src/link/errands.rs`: change. Open pages with `rundll32` and the default browser on Windows.
- `crates/ez-sandbox/src/win_time.rs`: create. Read the Windows time zone offset.
- `crates/ez-sandbox/src/lib.rs`, `crates/ez-sandbox/Cargo.toml`: change. Export the Windows time helper and keep the unsafe-code exception.
- `crates/ez/src/main.rs`: change. Use the Windows time zone offset.
- `crates/ez-sandbox/src/win_acl.rs`: create. Restrict a folder to the current user with `icacls`.
- `crates/ez-sandbox/src/lib.rs`: change. Export the Windows ACL helper.
- `crates/ez-core/src/session_log.rs`: change. Restrict the sessions folder on Windows.
- `crates/ez-tools/src/shell_output.rs`: change. Restrict saved output folders on Windows.
- `docs/tasks/README.md`: change. Add this card to the index.

## Behaviour

- Copying text on Windows writes it to the system clipboard; pasting an image saves a clipboard image to a private temporary PNG, or reports that there is none.
- Opening a web page on Windows hands the URL to the default browser.
- The screen clock uses the local time zone offset from Windows rather than a missing `date` command.
- Session folders and saved shell-output folders on Windows grant access only to the current user, SYSTEM and Administrators.
- Unix clipboard, browser and time zone behaviour is unchanged.

## Dependencies

None.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] On Windows, copy and paste text, paste an image, open a page, and check the clock is local time.
- [ ] `cargo test -p ez-core` and `cargo test -p ez-tui` pass on Unix and Windows.

## Out of scope

- A sandbox on Windows.
