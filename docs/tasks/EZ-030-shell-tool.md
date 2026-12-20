---
id: EZ-030
title: Add the shell tool
milestone: M1
crate: ez-tools
status: done
size: M
depends_on: [EZ-027]
---

## Goal

A crew member can run a command in the project, in a real terminal, and nothing the command started is left running afterwards.

## Files

- `crates/ez-tools/src/shell.rs`: create. `ShellTool`.
- `crates/ez-tools/src/terminal_text.rs`: create. Keeping a bounded amount of terminal output and turning it into plain text.
- `crates/ez-tools/src/lib.rs`: change. Export `ShellTool`, on Unix only.
- `crates/ez-tools/tests/tools/shell.rs`: create. `tests/tools/main.rs`: change. Declare it, on Unix only.
- `Cargo.toml`, `crates/ez-tools/Cargo.toml`: change. Add the crates below for Unix targets.

## Behaviour

- Input: `{ command, timeout_seconds? }`. The timeout is 120 by default and from 1 to 600.
- The command runs in the project directory with `$SHELL -c` when that shell is bash, zsh or sh, and `/bin/sh -c` otherwise. Its output goes to a pseudo-terminal of 50 rows and 200 columns, with `TERM=dumb`, `PAGER=cat` and `GIT_PAGER=cat`; other variables are inherited.
- Opening the terminal is tried up to ten times, because macOS can refuse one for a moment when many open at once.
- Standard input is `/dev/null`, so a command that reads input ends instead of waiting.
- Output: what the command printed, both streams together, as plain text. Escape sequences (CSI, OSC and the rest) and other control characters are removed, CRLF becomes a line feed, and a line rewritten with a carriage return keeps only its last text, so a progress bar is one line. Invalid UTF-8 is replaced.
- A command that fails ends its output with `[exit code 3]`, or with the name of the signal that ended it. This is still an `ok` result: the command ran. Success adds nothing.
- The first 4 MB and the last 4 MB of output are kept while it streams; a line says how many bytes were dropped between them. Memory stays bounded however much a command prints.
- When the command ends, every process left in its process group is killed before the leader is reaped, so its id cannot have been reused. Then the rest of the output is read, for at most 500 ms, in case a process that left the group still holds the terminal.
- On a timeout or a cancelled call, the group gets SIGTERM, and SIGKILL if it is still there after two seconds. A timeout is an error that holds the output so far and says how to allow more time. A cancelled call is the usual cancelled error.
- If the call's future is dropped, the group is killed.
- Blocking reads and waits run on their own threads, not in `spawn_blocking`, so a terminal that never closes cannot stop the runtime from shutting down.
- Errors as results: an empty command, a timeout out of range, a shell that cannot start.

## Dependencies

- `portable-pty` `=0.9.0` (MIT): opens the pseudo-terminal and starts a process in its own session on it.
- `rustix` `=1.1.6` with `process` (MIT or Apache-2.0): safe calls to signal a process group and to wait without reaping, since this crate forbids unsafe code.
- The `time` feature of `tokio`.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] Unit tests cover the text cleaning and the bounded output.
- [ ] Tests run real commands for: output of both streams, the working directory, an exit code, a signal, a command that reads input, a timeout with its output, a cancelled call, a background process that is gone afterwards, a child that ignores SIGTERM, and a dropped call.
- [ ] One test runs a short command 100 times and never loses its output.

## Out of scope

- Trimming long output for the model and saving the full text; the next card does that.
- Live output, colours and answering prompts; they need a protocol event.
- Permission prompts, the sandbox and which variables a command may see; `ez-core` and `ez-sandbox` decide that.
- Windows.
