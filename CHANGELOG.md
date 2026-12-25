# Changelog

User-facing changes in each ezCODE release, newest first. Each PR with a change
users will notice adds its line under Unreleased; at release the section gets the
version and date, and its text becomes the GitHub release notes.

## Unreleased

The first release of ezCODE, an open-source AI coding CLI for macOS and Linux. The [docs](https://get-ezcode.pages.dev/docs/) explain everything below.

### Models

- Use Anthropic, OpenAI, Google, Mistral, DeepSeek, OpenRouter or Amazon Bedrock with your own API key, which `ez` keeps in the system keychain. (#114, #132, #225, #226)
- While the system's keychain waits for its password, `ez` says what it waits for, and escape stops the turn and gives your message back. Local models do not ask the keychain. (#265)
- A keychain error is reported instead of looking like a missing key, and a key that failed to save is not treated as stored.
- Use local models from Ollama and LM Studio, or any server that speaks the OpenAI chat format. (#91, #207)
- Change the model during a session, and set how hard it thinks with `/effort`. (#132)
- See tokens, cache, cost and how full the context is, from the numbers the provider reports. (#106, #176)
- A reply that does not begin within 30 minutes, or then stays silent for five, ends with a retryable error, and a refusal is read for at most 30 seconds and 64 KiB.
- Tokens written to a provider's prompt cache are counted and priced.

### Sessions

- Work in several sessions at once, one per tab, each with its own queue and draft. (#94)
- Write while a turn runs: queue the message, steer the next step, or stop the step first. (#103)
- Attach images with `@`, by dragging a file into the terminal, or from the clipboard with ctrl+v. (#197)
- Find text in a session with ctrl+f, run your own commands with `!`, and see the model's to-do list beside the conversation. (#89, #95, #109)
- Every session is saved on your computer. Resume, fork or delete one from `/sessions`. (#94, #176)
- When you quit during a turn, choose whether it continues in the background or stops. The next `ez` in the project shows the result. Two terminals can show one session. (#138, #193)
- `ez` compacts a long conversation before it fills the model's context, and the turn continues. `/compact` does it at any time. (#92, #195)

### Changes to your files

- Review every change in one or two columns with `/diff`, send a file back with a note, and have the changes committed with `/commit`. (#95)
- Rewind to any message with escape twice: the conversation goes back, and so do the files, also those that a command changed. It works after a restart, and leaves alone what another tab changed and any file that something else changed since. (#92, #154, #160, #247, #248)

### Permissions

- Four modes: Ask, Build, Auto and Bypass. Build edits the project and runs commands in a sandbox without asking. Auto never asks and has the model check risky steps. Bypass has neither sandbox nor checks. (#100, #150)
- On macOS, a command in the sandbox can change only the project, temporary folders and its own cache, and cannot open your keychain, folders with keys such as `~/.ssh`, or files such as `.env`. In Build, `ez` asks before a command reaches a new site. There is no sandbox on Linux yet, so Build asks before each command there. (#150, #152)
- Allow and deny rules for commands, files and web addresses. A deny rule holds in every mode, also when the command is wrapped in another one. (#93, #120, #121)
- A project's own configuration can ask for more care. It cannot allow commands, loosen the mode or set the address of a provider. (#85)
- After a turn has read a web page, allow rules stop covering commands and pages until your next message. (#123)
- Commands in the sandbox cannot open files that hold secrets, such as `.env`, `.netrc` and SSH keys. Templates such as `.env.example` and files an allow rule names stay readable. (#276)
- A project's configuration can lower the permission mode, not raise it.
- Commands in the sandbox can reach a site by its IPv6 address, with or without a port.

### Tools

- The model reads, searches, edits and writes files, runs commands, uses git, reads web pages and searches the web. Searches go to Exa and need no account. (#74, #236)
- Skills in the open Agent Skills format work, also those you have for Claude Code, opencode and Cursor. (#156, #205)
- `ez` reads `AGENTS.md`, `CLAUDE.md` and the instruction files of Gemini CLI, Codex, opencode, Cursor and GitHub Copilot. (#121, #146, #205)
- `ez import` turns the slash commands of Claude Code, Codex, opencode and Cursor into skills. (#206)
- A command in the sandbox no longer runs when its network proxy cannot start; the tool reports the failure instead.
- Stopping a git operation also ends its hooks and the processes they started.
- Web pages whose content type names HTML in capital letters are converted to Markdown, and search replies whose event data spans several lines are read whole.
- The note on shortened command output counts the lines that were left out correctly.
- Skills marked `disable-model-invocation: true` are only for you: the model is not told about them, and the `skill` tool does not open them for it.
- The `skill` tool stops when you stop a turn, refuses a `SKILL.md` over 10 MB, and leaves out files your rules close.

### The terminal

- A full-screen interface with mouse support, in dark, light, mono and your terminal's own 16 colours. (#170, #172, #176, #252)
- Tabs, the bottom bar, tokens, tool calls and thinking each come in several styles, in `/settings`. (#164)
- Replies and questions carry no name while a session has one member. (#253)
- A native program of about 10 MB that uses 35 MB of memory with its background server, and less than 1% of a CPU while it waits. (#166, #168, #228)
- What you copy stays on the clipboard after you close the terminal, on X11 too. (#267)
- The header error badge now says "error", has its own click area beside "needs you", and opens login only for a missing-key error.
- The command palette shows shift+tab only beside cycle mode, and Help describes ctrl+c clearing the prompt, stopping a turn, or pressing twice to leave.

### Scripts and upkeep

- `ez doctor` says what to do in a terminal that does not report 24-bit colour. (#266)
- `ez -p` prints one reply and exits. `ez --json` prints events, one JSON object per line. (#91)
- An install script downloads the newest release, checks its SHA-256 digest and puts `ez` in `~/.local/bin`. (#219)
- On Linux the program is 10 MB for ARM and 13 MB for Intel and AMD. The memory it uses was measured on a Mac. (#268)
- `ez doctor` checks the setup, `ez update` installs the newest release, and `ez schema` prints a schema for the configuration file. (#128, #198)
- On a Linux without a keyring, `ez doctor` says so, and `ez` uses the key in the environment variable without asking the keyring again. (#264)
- `ez` sends no telemetry. The [privacy page](https://get-ezcode.pages.dev/docs/privacy) lists every address it contacts. (#236)

Nothing released yet. ezCODE is in development; see [the roadmap](docs/roadmap.md).
