# ez-ext

Layer 3, what others bring to ezCODE: connecting to MCP servers with `rmcp` and offering their tools as `ez_tools::OutsideTool`, and running hooks.

## Belongs here

- `project_file.rs`: reading `.mcp.json` from a project and expanding `${VAR}` and `${VAR:-default}` from an `ez_protocol::Environment`.
- `marks.rs`: what a server and its tools looked like when the user said yes, and what is different now.
- `trust.rs`: the file those answers are kept in.
- `handler.rs`: what ezCODE says about itself to a server, and what it hears between calls.
- `connection.rs`: running one MCP connection in its own task, with startup limits, stderr logs, URL checks, and bounded retries.
- `ground.rs`: what all servers of a session share, and starting one for a first look when the user says yes.
- `servers.rs`: managing all configured MCP servers in the background and exposing their ready tools and states.
- `tool.rs`: wrapping one MCP tool as `ez_tools::OutsideTool` through `ez_core::run_guest`.
- `hooks.rs`: running the hooks of a moment side by side and putting together what they say. In `hooks/`: `matching.rs`, which tools one is for; `event.rs`, what it hears; `answer.rs`, what it says; `trust.rs`, which project's hooks the user agreed to.

## Does not belong here

- Wiring MCP servers and hooks into sessions: `ez-server`. The moments of a turn: `ez-core`.
- Deciding permissions or enforcing the sandbox: `ez-core` and `ez-sandbox`.
- Terminal screens or dialogs: `ez-tui`.
- Config file types and schemas: `ez-protocol`.

## Rules

- Treat every message, tool description, schema and answer from a server as untrusted input.
- A hook makes a permission stricter, never looser. One that goes wrong before a tool keeps the tool from running.
- Never log environment variable values or HTTP header values, and never put them in errors.
- Strip hidden characters from tool descriptions before showing them to a model; compare raw descriptions in `trust.rs`.
- Every test uses local child processes (`guest/main.rs`, one mode for each way to go wrong), never a real network.
