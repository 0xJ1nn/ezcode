---
id: EZ-036
title: Run commands in PowerShell on Windows
milestone: M1
crate: ez-tools
status: done
size: M
depends_on: [EZ-031, EZ-032]
---

## Goal

The shell tool runs commands in PowerShell on Windows, with deny rules that follow PowerShell syntax, aliases, wrappers and case. A timed-out or cancelled command ends together with the processes it started.

## Files

- `crates/ez-core/src/command_powershell.rs`, `crates/ez-core/src/command_powershell/split.rs`: create. Split a PowerShell line into commands and inner scripts, and mark variables and subexpressions as unknown.
- `crates/ez-core/src/command_heredocs.rs`: create. Leave out Unix here-document bodies before a line is read as PowerShell, keeping PowerShell here-strings.
- `crates/ez-core/src/command_spellings.rs`, `crates/ez-core/src/command_words.rs`, `crates/ez-core/src/lib.rs`: change. Add PowerShell spellings to shell rules on Windows and share the quoted placeholder.
- `crates/ez-core/src/permissions.rs`: change. Compare shell rules without case on Windows, also for commands that cannot be read ahead.
- `crates/ez-core/tests/powershell_rules.rs`: create. Test deny rules with separators, call operators, wrappers, aliases, variables, subexpressions and case.
- `crates/ez-tools/src/command_run_windows.rs`: create. Run the command in PowerShell, keep both streams, apply the timeout and cancellation, and request an exit code note.
- `crates/ez-tools/src/win_tree.rs`: create. End a process tree with `taskkill /T /F`.
- `crates/ez-tools/src/git.rs`: change. End the git process tree when a call is cancelled on Windows.
- `crates/ez-tools/src/lib.rs`, `crates/ez-tools/src/sites.rs`: change. Compile the shell tool and its Windows runner on Windows, and gate Unix-only timing.
- `crates/ez/src/tools_adapter.rs`, `crates/ez-tools/tests/tools/main.rs`: change. Offer the shell tool on Windows and include its schema.
- `crates/ez-bench/src/contenders.rs`: change. Guard Unix-only test imports so the workspace tests compile on Windows.
- `docs/tasks/README.md`, `CHANGELOG.md`: change. Add this card to the index and record the user-visible change.

## Behaviour

- On Windows, the shell tool runs each command with `powershell.exe -NoLogo -NoProfile -NonInteractive -Command`, in the project folder, with both streams in one result and `[exit code N]` when it fails.
- On Windows, there is no sandbox yet; the permission rules ask before a command as on Linux.
- Deny rules on Windows follow PowerShell; the command segment separator, call operator, subexpressions and braced scripts, `cmd` and `powershell` wrappers, common aliases such as `rm`, `del`, `cat`, `ls`, `curl` and `iex`, and variables that stay unknown. A rule that may cover unknown text refuses the command.
- Shell rules compare case-insensitively on Windows, also for open commands.
- A timeout or cancellation ends the PowerShell process and its children; the cancellation of a git call does the same.
- Unix targets compile and behave as before.

## Dependencies

- EZ-031, EZ-032.

## Acceptance

- [ ] `cargo test -p ez-core --test powershell_rules` passes on Windows.
- [ ] `cargo test -p ez-tools --all-features command_run` passes on Windows.
- [ ] `cargo test --workspace --exclude ez-bench --all-features` passes on Windows.
- [ ] On Windows, a shell call runs in PowerShell, timeout and cancel end its children, and deny rules hold for aliases, wrappers, variables and either case.

## Out of scope

- A sandbox on Windows.
- Other shells such as `cmd` or Git Bash.
