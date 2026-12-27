# ez

Layer 4, the binary a user runs: the argument surface, the TUI, print mode (`-p`) and JSON mode. Every other crate is a library this one starts.

## Belongs here

- Reading the arguments and choosing the surface: the TUI, print mode or JSON mode.
- `host/` runs the sessions. `server/` runs the host as a background process that windows connect to; what differs between systems is in `server/transport_unix.rs` and `server/transport_windows.rs` only. `link/` connects a window to the server, or to a host in its own process.
- The exit codes a script sees.
- `anyhow` for the errors a person reads on a terminal.

## Does not belong here

- The turn loop, config or permissions: `ez-core`.
- Any screen: `ez-tui`.
- Code another crate would use: this crate depends on the others, and nothing depends on it.

## Rules

- Raise `WIRE` in `server/wire.rs` with every change to `UiAction`, `UiUpdate`, `Start` or `News`: an older server may still be running. `Hello` and `Welcome` never change.
- `anyhow` belongs in this binary only; the crates it calls return typed errors.
- A command, flag or exit code ships with its docs in the same change.
