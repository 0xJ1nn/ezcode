---
id: EZ-039
title: Pass the checks and release check on Windows
milestone: M1
crate: xtask
status: done
size: M
depends_on: [EZ-031, EZ-036, EZ-037, EZ-038]
---

## Goal

`cargo xtask check` runs the gates that apply on Windows, and the terminal driver of the release check drives `ez` through a Windows pseudoconsole so the interactive checks can run on Windows.

## Files

- `crates/xtask/src/main.rs`: change. On Windows, run formatting, clippy without `ez-bench`, layers, the workspace tests without `ez-bench`, the repository checks and the release build; point the lefthook note at its Windows installer.
- The maintainer's release-check terminal driver, outside this repository: change. Add a Windows pseudoconsole driver that launches `ez`, provides a screen, feeds keys and reports the exit status.
- `docs/tasks/README.md`, `CHANGELOG.md`: change. Add this card to the index and record the change.

## Behaviour

- On Windows, `cargo xtask check` stops at the first failed gate and runs the gates in order.
- On Unix, the gates stay as before.
- The release-check terminal driver starts `ez` in a pseudoconsole on Windows, sends keys including escape sequences, reads the screen and returns the exit code.

## Dependencies

- EZ-031, EZ-036, EZ-037, EZ-038.

## Acceptance

- [ ] `cargo xtask check` passes on Windows, macOS and Linux.
- [ ] The release check's interactive sections run against a Windows build through the pseudoconsole.

## Out of scope

- `ez-bench` measurements on Windows.
