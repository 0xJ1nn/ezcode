# ez-server

Layer 4, the process that runs the sessions, and the windows onto them. `ez server run` is a call to `run`.

## Belongs here

- `host/`: runs the sessions, one runner each. Whether a window is in the same process or at the other end of a socket makes no difference in there.
- `serve.rs`: lets windows in. `listen_unix.rs` and `listen_windows.rs` hold everything that differs between systems.
- `own_host.rs`: the same host inside a window's process, for when no server can be reached.
- `hooks.rs`: which hooks a session has, and whether those of its project may run. `host/hooks_view.rs`: the same for a window that shows them.
- `mcp.rs`: which MCP servers a session has, when they start, and what the user hears of them. `host/mcp_desk.rs`: the same servers for a window that shows them.
- `host/skills_view.rs`: the skills of a folder for a window that shows them.
- Connecting a provider, finding its key, and what a session opens with.

## Does not belong here

- The turn loop, config files or permissions: `ez-core`.
- Anything drawn, or a word printed for a person: the windows and `ez`.
- The window's side of the connection: `ez-client`. The messages: `ez-protocol`.

## Rules

- `Host` and its messages stay private. A window reaches it through `ez-client`.
- Raise `WIRE` in `ez-protocol` with every change to what goes over the socket: an older server may still be running.
- Errors are the enums in `error.rs`; `anyhow` belongs in `ez`.
