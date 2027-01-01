# ez

Layer 4, the binary a user runs: the argument surface, the TUI, print mode (`-p`) and JSON mode. Every other crate is a library this one starts.

## Belongs here

- Reading the arguments and choosing the surface: the TUI, print mode or JSON mode.
- `link.rs` ties the terminal to its connection, and `errands.rs` holds what this process does for it by itself. `server.rs` prints what `ez server` says, `mcp.rs` and `mcp_sign_in.rs` what `ez mcp` does.
- `acp/` is ez in an editor: `mod.rs` takes the requests, `session.rs` and `hearing.rs` are one session, `words.rs` puts its events in the words of the protocol.
- The exit codes a script sees.
- `anyhow` for the errors a person reads on a terminal.

## Does not belong here

- The turn loop, config or permissions: `ez-core`.
- Any screen: `ez-tui`.
- Running the sessions: `ez-server`. Reaching the server: `ez-client`.
- Code another crate would use: this crate depends on the others, and nothing depends on it.

## Rules

- `anyhow` belongs in this binary only; the crates it calls return typed errors.
- A command, flag or exit code ships with its docs in the same change.
