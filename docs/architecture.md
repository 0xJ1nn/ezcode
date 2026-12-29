# Architecture

ezCODE is one Cargo workspace of small crates, built into a single `ez` binary. Each crate has one job, a small public API in its `lib.rs`, and its own `AGENTS.md`. This page explains the shape and the reasons for it; the rules themselves are in [`AGENTS.md`](../AGENTS.md).

## Why Rust

The aim is the fastest and most pleasant AI coding tool there is, on any machine. A native binary starts in milliseconds, draws every key within a frame, sits near zero CPU while it waits, and installs without a runtime. Rust also lets the browser, desktop and phone tools, the sandbox and the language servers live in the same codebase as the terminal UI, instead of beside it.

## Layers

```
4  surfaces    ez · ez-tui · ez-client · ez-server · site
3  features    ez-crew · ez-memory · ez-skills · ez-ext · ez-motion · ez-lsp · ez-index · ez-bench
2  engine      ez-core · ez-models · ez-tools · ez-sandbox
1  contracts   ez-protocol
```

A crate depends only on crates in lower layers, or on crates in its own layer through their public API. The table in `crates/xtask/src/layers.rs` names the crates each one may use, and `cargo xtask layers` fails on any other. The point is that any one crate can be understood, tested and changed by reading it and the layers below it, which keeps each task small enough for one person or one model.

## Crates

| Crate | Layer | Job | State |
|---|---|---|---|
| `ez-protocol` | 1 | Events, messages, config and wire types (serde), with the JSON Schema generated from them (schemars) | built |
| `ez-models` | 2 | Provider logins, the model catalog, streaming over the six API formats providers share, local models through Ollama and LM Studio | built |
| `ez-core` | 2 | Sessions, the turn loop, permissions, config loading, checkpoints for rewind, the event bus | built |
| `ez-tools` | 2 | `read`, `edit`, `write`, `shell` in a pty, `search`, `web`, `git`; each tool is one module with its schema and tests | built |
| `ez-motion` | 3 | Loaders and the scenes of Home as pure frame functions | built |
| `ez-tui` | 4 | Full-screen adaptive terminal UI on ratatui and crossterm: sessions in tabs, dialogs, mouse and keys | built |
| `ez` | 4 | The binary: arguments, the TUI, print mode (`-p`) and JSON mode | built |
| `ez-bench` | 3 | The speed targets, and small coding tasks scored on pass rate, tokens, cost and time, side by side with other tools; later tasks in real repos | started |
| `ez-sandbox` | 2 | Seatbelt on macOS, bubblewrap and a seccomp filter on Linux; Windows later | built for macOS and Linux |
| `ez-crew` | 3 | Members people make, their messages, checks of each other's work, schedules, worktrees and merges; workflows | v0.3 |
| `ez-lsp` | 3 | Errors from language servers after each change | built |
| `ez-ext` | 3 | MCP client with sign-in, hooks; later Rune scripts and WebAssembly plugins | started |
| `ez-memory` | 3 | The optional Markdown vault, taste learning, recall with citations, memory providers | v0.4 |
| `ez-skills` | 3 | `SKILL.md` and command discovery and loading, installing skills from git repositories | built |
| `ez-index` | 3 | A tree-sitter map of the repo, so the crew reads less to find more | v0.4 |
| `ezcode` | 4 | The desktop app: a native window onto the running sessions, drawn with Rune | started, v0.3 |
| `ez-client` | 4 | A window's connection to the running sessions: finds or starts the background server and connects again when it ends. Reads replies and tool calls for every window | built |
| `ez-server` | 4 | The background server that runs the sessions; later also a local HTTP and WebSocket API, for the phone and editors | built, the API in v0.3 |
| `ez-browser`, `ez-desktop`, `ez-phone` | 4 | Browser, desktop and phone use, as bundled MCP servers any tool can run | `ez-browser` built, the others v0.5 |

## The terminal UI

`ez-tui` is one loop over three inputs: terminal events, events from `ez-core`, and animation ticks. State is one enum per screen; input becomes commands from a single registry, so every action has a key, a click target and a palette entry, and tests can check each command has all three. Rendering is a pure function of state into ratatui's buffer, which makes every screen testable as text. What moves on screen glides to its place by the time that passed since the last frame, so a slow terminal gets fewer steps and not a longer wait, and the loop sleeps when nothing is on its way.

```
ez-tui/src/
  app/          the loop: input, core events, and when a frame is due
  store/        one view per session, the tabs, and what each event changes
  commands/     the registry of every action
  input/        keys and clicks, one file per concern
  prompt/       wrapping, folded pastes, the lists for / and @, the ways to send
  markdown/     parsing and drawing replies
  styles/       tabs, bar, tokens, tools and thinking, one file per style
  screens/      one file per screen or dialog
  kit/          panes, light, gauges and graphs, buttons, diffs, text, scrollbars
  theme/        the ez dark, ez light, ez mono and 16-colour looks, and how light mixes into them
```

The screens are designed first, cell by cell. A port copies the design's characters, colours, spacing and timing exactly.

## Ported code

[pi](https://github.com/earendil-works/pi) by Earendil Inc. (MIT) already handles some 50 model providers in TypeScript. ezCODE does not run it; `ez-models` ports what it needs into Rust. Each ported file names its upstream path and commit at the top, and pi's license notice is kept. The same applies to any other source.

## Data flow of one turn

1. A surface (`ez-tui` through `ez-server`, or print mode) sends a message to an `ez-core` session.
2. `ez-core` loads config and `AGENTS.md` files into the system prompt; `ez-server` assembles it. Roles and recalled notes are planned to reach it through traits `ez-core` defines, with `ez-crew` and `ez-memory` implementing them once those crates exist, so `ez-core` never depends on a crate above it.
3. `ez-core` runs the turn loop, streaming from the model through `ez-models`.
4. Tool calls go through the permission check, then to a tool from `ez-tools`, inside `ez-sandbox` where it applies. A tool from outside, such as one of an MCP server, joins the same list as `server__tool`: it asks unless a rule names it, and its answer counts as untrusted text. Pictures in the answer go to the model after the results of all calls of that step. When the definitions of these tools take more than `guests.share` percent of the context window, a request has their names, and the model reads a definition with `find_tools` and calls the tool with `use_tool`. The list of a request stays the same that way, so the provider's cache holds. Rules, hooks, events and the user get the tool that is called. `ez-ext` is planned to bring the first ones.
5. Before each request, `ez-core` compares the size of the conversation with the limits of the model from the catalog. A conversation that is almost full is compacted: a summary replaces the older messages. The same happens once when the provider rejects a request as too long.
6. Every step is an `ez-protocol` event on the bus, appended to the session's JSONL log. Surfaces render events; they never reach into `ez-core`.
7. When `ez-memory` exists, it will read those events and write what was learned to the vault at the end.

The host in `ez-server` runs one task per open session, so sessions work side by side. The screen names the session in every action, and every event names the session it came from.

## The background server

On macOS, Linux and Windows, the host runs in a separate process, the background server. A turn therefore continues after the terminal that started it closes. `ez -p` and `ez --json` run without the server.

- **Start.** `ez` starts its own binary as the server if none is running. It draws the first screen without waiting for the server. If the server cannot start, the host runs inside the `ez` process and a turn stops when that process exits.
- **Quitting.** If a session in the window is running when the user quits, `ez` asks whether to keep it running, stop it or stay. `StopAll` stops the turn and removes the work that waits for its end, so nothing more is sent to the model. A terminal that is closed directly cannot ask, and its sessions keep running.
- **Exit.** The server exits when no window is connected and no turn is running.
- **Single instance.** The server holds a file lock while it runs. The operating system releases the lock when the process exits for any reason, so no stale lock remains.
- **Socket.** The server keeps its files in `~/.local/state/ezcode/server`, a folder that only the user can open. On macOS and Linux it listens on a Unix socket there. On Windows it listens on a loopback TCP port, and the port and a random token are kept in that folder; a connection is served only after it sends the token. It accepts no connection from outside the computer. Messages are JSON, one value per line: a window sends actions, and the server sends updates to draw.
- **Several windows.** Several windows can show one session. A window that connects receives all past events, then each new event once. Each approval request has a number, and only the first answer to that number is used.
- **Environment.** Commands and provider keys use the environment variables of the window that opened the session. The server keeps them in memory and does not write them to disk.
- **Unsent text.** When a window closes, its unsent text is written to a file next to the socket. Queued messages are written there when the server stops. A session whose turn was still running opens automatically in the next window in the same project.
- **Updates.** When a newer version of `ez` connects, the running server finishes its turns and exits. The newer version then starts its own server. Two versions never run the same session.
- **Crashes.** Each event is written to disk before a window receives it. After a crash, an open window starts a new server and resumes its sessions. An interrupted turn is marked and can be retried. Queued messages are lost.

Because surfaces only consume `ez-protocol` events, the terminal, the desktop app and a phone can all show the same session.

## Storage

- **Sessions:** a JSONL log per session is the record: readable, greppable and safe if `ez` is killed mid-write. The list of sessions is read from the logs, and only the ones written to since are read again.
- **Config:** JSONC, at `~/.config/ezcode/config.jsonc` and `.ez/config.jsonc` in a project. The schema is generated from the Rust types, so editors complete it. A project's file comes with its code, so it may set how `ez` looks, suggest a model and add deny rules, but not set `base_url`, allow a command or loosen the permission mode. Its hooks need the user's yes. Saving a setting changes that key in the user's file and nothing else.
- **Rewind:** a turn keeps what its files held before and after. For an edit the tool names the file. For a command, `ez-core` compares the project before and after it, with a git repository of its own beside the sessions; the project's repository is not touched. Ignored files and files over 10 MB are left out. What another session edits while the command runs is left out too. A file that changes while commands of two sessions run has no known author, so a rewind leaves it alone. If a file cannot be put back, no turns are forgotten, the files that failed are named, and the rewind can be tried again. This works among the sessions of one process, which all tabs and windows share. An `ez -p` that runs beside them is not seen.
- **Permissions:** rules are matched against the command, address or path a tool call names, and against the file behind a link. Deny wins, in every mode. A line whose commands cannot all be read is not covered by an allow rule. Once a turn has read a web page, allow rules stop counting until the user's next message.
  - **Plan** changes nothing: edits, commands and commits are refused, a tool from outside asks each time, and the model is told so with the user's message. Its `plan` tool ends the turn with the plan as data. When the user takes it, the session goes to Build or Auto and a message tells the model to build it.
  - **Ask** asks before every change and command.
  - **Build** edits files in the project and runs commands in the sandbox. It asks before a command leaves the sandbox, before a file with secrets such as `.env` is read, and before a file other programs run or obey later is changed (`.git`, `.vscode`, shell startup files).
  - **Auto** never asks. What Build would ask about, the model checks in a request of its own that holds only the user's words and the step. Anything but a clear yes refuses it.
  - **Bypass** never asks, uses no sandbox and checks nothing.
- **Sandbox:** `ez-sandbox` runs a command so that it writes only to the project and to temporary folders, and cannot read keys. It reaches the network only through a proxy that lives as long as the command and asks about each site: the user in Build, the model in Auto. macOS uses Seatbelt. Linux uses `bwrap` for the disk and the network and a seccomp filter against ways around them; `ez` starts itself inside to put the filter on and to lead the proxy in. Where neither works, Build asks before commands, and Auto has them checked.
- **Hooks:** commands under `hooks` in the config, in the shape other coding tools use. They run outside the sandbox at `SessionStart`, `PreToolUse`, `PostToolUse` and `Stop`, side by side, and get the event as JSON on their input, with `Bash`, `Edit`, `Write`, `Read`, `Grep`, `WebFetch` and `mcp__server__tool` for the names of tools.
  - Exit code 0 lets it go on. Exit code 2 refuses the tool, or keeps the turn going, and the model reads why from the error stream. JSON on the output can say the same with `decision` and `permissionDecision`, add `additionalContext`, or end the turn with `"continue": false`.
  - A hook makes a permission stricter, never looser: `ask` has the user asked in every mode, `allow` changes nothing. It cannot change a call or its result.
  - Before a tool, a hook that fails, takes longer than its `timeout` (600 seconds unless it says otherwise) or answers nonsense keeps the tool from running. At the other moments one line says so and the turn goes on. When hooks keep a turn going eight times and the model does nothing in between, the turn ends.
  - Hooks in a project's `.ez/config.jsonc` run only after `ez hooks allow`, until they change.
- **Code checks:** with `lsp` in the user's config, `ez-lsp` asks the language servers of this computer after each step that changed files. It starts one when a file of its language is read or changed, and keeps it for the session. What it finds is added to the result of the last edit of the step, so the model reads it before it goes on.
  - Only errors count: those in the changed files, and those in other files that were not there before. An answer to an older version of a file is not used.
  - A server runs in the sandbox where there is one, without the network, since some run code of the project. A project cannot turn checks on or name a server.
  - A server that is missing, slow or broken costs one line, and the turn goes on. `guests.start` and `guests.tries` count for it too.
- **Other models:** `models` in the user's config names a model that sums up (`summary`), one that checks steps in Auto (`check`), and those that go on with a turn whose model does not answer (`fallback`). None is set by default, and a project cannot set one.
  - A model counts as not answering when its provider refuses for good, is still failing after three more tries, or asks for a longer wait than those tries take. A conversation that is too long does not count, and neither does a reply that broke off.
  - The next model works until the turn ends. One that has no key or cannot hold the conversation is passed over. The session keeps its model, and `model.stepped_in` says who does the work and why.
  - When the model for summaries or checks does not answer, the one of the session does its work.
- **Browser:** `ez browser` is an MCP server that uses the Chrome or Chromium of this computer. `"mcp": { "browser": { "command": "ez", "args": ["browser"] } }` in the user's config connects it to `ez`, and any other tool that speaks MCP can start it the same way.
  - The model gets a page as text, the way a screen reader has it: a number, a role, a name and a value for each thing on it. It names the number to click or write, and can press keys, change tabs and take a picture. Clicks and keys are real input events.
  - The browser runs without a window and with an empty profile, which is deleted when it ends. It is reached over two pipes, so no port is open. A process around the browser deletes the profile, also when the driver was killed: a shell on macOS and Linux, `ez` itself on Windows.
  - What stands in a password field is never sent to the model. Addresses that are scripts are refused, and pages from the disk need `--files`. Files a page offers are not saved. A question of a page, such as "Delete all?", is answered with no unless the call says yes.
  - A page that gives no sign of life for 30 seconds, or for what `--time` says, is closed, and the next call works again.
- **Web search:** `web_search` in the user's config: `exa` (used when nothing is set), `parallel`, or `{ "searxng": "<address>" }` for a server of one's own, which needs `json` among its `search.formats`. Exa and Parallel need no account up to their free limits; a key in `EXA_API_KEY` or `PARALLEL_API_KEY` lifts them. The answer names the service. When it fails, no other is asked.
- **Skills:** folders with a `SKILL.md`, in `.ez/skills` of the project or `~/.config/ezcode/skills`, and in the folders of `.agents`, Claude Code, opencode and Cursor. The nearest one of a name counts. The system prompt lists names and descriptions, in at most 8,000 characters; the `skill` tool opens one.
  - `ez skills add` fetches one commit of a repository with git, over `https`, `ssh` or from this computer, with hooks off. It shows the files and asks, then copies the skill beside the config and remembers the address, the commit and the id of each file in `skills/.installed.json`.
  - A link in a skill is refused. `ez skills update` shows the difference before it replaces anything, and says when the user changed the skill.
- **Commands:** Markdown files in `.ez/commands` of the project or `~/.config/ezcode/commands`, which only the user starts, with `/name`. A skill of the same name counts instead. In a project, a link that leads out of it is passed over.
- **Secrets:** API keys and tokens live in the OS keychain, through `ez-core`'s secret store only.

## Where things are decided

- **Rules:** [`AGENTS.md`](../AGENTS.md) and each crate's `AGENTS.md`.
- **What to build next:** [`docs/tasks/`](tasks/).
- **Where the product is going:** [`docs/roadmap.md`](roadmap.md).
