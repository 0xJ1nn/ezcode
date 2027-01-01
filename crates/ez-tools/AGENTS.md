# ez-tools

Layer 2, the tools a model can call: `read`, `edit`, `write`, `shell` in a pty (in PowerShell on Windows), `search`, `web` and `git`. Each tool is one module with its schema, its implementation and its tests.

## Belongs here

- One module per tool, named after the tool: `read_file.rs` holds `read_file`.
- The schema each tool publishes, so a model knows what to send.
- The tests of each tool's behaviour, on temporary files and directories.
- `outside.rs`: the list of tools others bring, and the names a model calls them by.
- `find_tools.rs`: looking their definitions up, when a request carries only the names.
- `piped.rs`: a command that reads an input and answers on its output, for hooks.

## Does not belong here

- Deciding whether a call is allowed: `ez-core` asks the user and passes the permission on.
- Streaming from a model or listing one: `ez-models`.
- Enforcing the sandbox: `ez-sandbox` wraps the work; a tool does not reimplement it.
- Anything a screen draws.

## Rules

- Validate the arguments at the boundary with an `ez-protocol` type, then trust the type.
- File and process work goes through tokio's APIs or `spawn_blocking`, never blocking the runtime.
- `command_run` holds what every system shares: time limits, stopping, trimming and exit codes. Only how a command starts and ends is in `command_session_unix.rs` and `command_session_windows.rs`.
- A test creates its own temporary directory, and never uses a real network or model.
