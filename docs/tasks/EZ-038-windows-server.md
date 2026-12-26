---
id: EZ-038
title: Run the background server on Windows
milestone: M1
crate: ez
status: done
size: M
depends_on: [EZ-031]
---

## Goal

The background server runs on Windows, so a turn continues after the terminal closes and several windows can show one session.

## Files

- `crates/ez/src/server/mod.rs`: change. Keep the Unix socket path on Unix and add a token and address file in the private server folder on Windows.
- `crates/ez/src/server/serve_windows.rs`: create. Listen on a loopback port, require the token line, serve windows with the same protocol, write a readiness line and remove the address file on exit.
- `crates/ez/src/server/call_windows.rs`: create. Connect to the loopback server with the token, start a detached server when none is running, and wait for its readiness line.
- `crates/ez/src/server/command.rs`: change. Use the shared stream type instead of the Unix stream.
- `crates/ez/src/link/mod.rs`, `crates/ez/src/link/served.rs`: change. Use the shared stream type and serve windows on Windows too.
- `crates/ez/src/main.rs`: change. Enable the server command on Windows.
- `docs/architecture.md`: change. Describe the Windows transport and remove the Windows fallback.
- `docs/tasks/README.md`, `CHANGELOG.md`: change. Add this card to the index and record the user-visible change.

## Behaviour

- On Windows, the server binds `127.0.0.1` on a free port, writes the port and a random token to files in the private server folder, and serves a connection only after it sends the token.
- The command starts the server detached when no server is reachable, waits for the readiness line, and keeps the lock in the server process.
- Quitting with a running turn keeps it running. The next `ez` in the project opens the finished turn, and two windows show one session.
- The Unix socket behaviour is unchanged.

## Dependencies

- EZ-031.

## Acceptance

- [ ] On Windows, `ez server` reports the running server and sessions, `ez server stop` stops it, and both commands say when it is not running.
- [ ] On Windows, quitting during a reply and choosing the background keeps the turn; the next `ez` shows its result, and two windows share one session.
- [ ] The background section of the release check passes on Windows.
- [ ] Unix targets compile and use the Unix socket as before.

## Out of scope

- A sandbox for the server.
- Authentication beyond the local token.
