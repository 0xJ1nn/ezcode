# Roadmap

Terminal first. Then the desktop app, together with the crew. Mobile later.

ezCODE ships in phases. Each phase moves forward when it passes its exit criteria, not on an arbitrary date.

## Phase 0 · Foundations (done)

- Cargo workspace in four layers with enforced boundaries, lints and repository checks.
- Protocol events and generated JSON Schema.
- Landing page.

**Exit criteria:** checks are green on the workspace, the site is up, and M1 task cards are ready for contributors.

## Phase 1 · Terminal (now)

| Release | Name | Ships |
|---|---|---|
| v0.1 | The core | `ez` in any folder: native Rust binary, terminal UI for any window size (Ask, Build, Auto and Bypass modes, several sessions side by side, steering a running turn), setup on the first run. Direct API and local providers (Ollama, LM Studio), one list of models and providers, and switching the model mid-session with `/models`. Read, edit, write, shell, search, web and git tools. Permission prompts, a sandbox for commands (macOS first), diff viewer and per-turn rewind. `SKILL.md` skills. Sessions, usage with context, settings, help. A local background server that finishes running turns after the terminal closes. Print (`-p`) and `--json` modes, `ez doctor`, `ez update`, import from other tools. `ez-bench`, a tool in this repository, compares `ez` side by side with Claude Code, Codex, omp, opencode and pi. Builds for macOS (signed), Linux and Windows, installed with npm or a script. |
| v0.2 | Connected | MCP client with OAuth and on-demand tool discovery, hooks, custom commands, installing skills, a choice of web search, browser use (`ez-browser`). Plan mode, model routing and fallbacks, a verify loop with LSP diagnostics, the sandbox on Linux (bubblewrap/seccomp). `ez` inside editors that support the Agent Client Protocol (ACP). Parallel read-only tools, background shell jobs, proactive compaction, ChatGPT OAuth sign-in, collapsed tool calls and Soft Glass UI. |

**Exit criteria:** outside users run `ez` daily and file real issues; the alpha group goes a week without a crash report; install takes under a minute.

## Phase 2 · Desktop app and crew (next)

| Release | Name | Ships |
|---|---|---|
| v0.3 | The desktop app and your crew | Both arrive together, on the background server that already runs terminal sessions. |

**The desktop app**

- A native app for macOS, Windows and Linux, written in Rust with no browser engine inside.
- Many sessions at once, diff review and approve, crew status, a side panel of widgets that fits the session.
- Widgets of your own, for one session or pinned to all of them. A widget that breaks stops alone.
- `ez-server`: the background server gains a local HTTP and WebSocket API with typed contracts. CLI and desktop share live sessions.

**The crew**

- You make each member: its role, model, tools, rules and memory. ezCODE brings none of its own, and works without a crew too.
- Members and sessions write to each other and check each other's work.
- Members can start at a set time or on an event, also while no window is open.
- One queue for every question that needs you. A separate copy of the project for each member that writes, and a merge step you see.
- Workflows: the steps of a task in order, each with its own model, permissions and proof.

**Exit criteria:** desktop covers every CLI workflow, opens in under a second, and continues live terminal sessions seamlessly. Two members work with every window closed, and no message is lost when the server restarts.

## Phase 3 · Memory, plugins and 1.0

| Release | Name | Ships |
|---|---|---|
| v0.4 | Remembers you | Optional memory, off until turned on: plain-Markdown vault that opens in Obsidian, editable taste learning, cited recall, memory providers. New skills learned from work. |
| v0.5 | Make it yours | Themes, loader packs, scripts and WebAssembly plugins, keymap presets, and ezHub (a GitHub-based index of community skills, roles and plugins). The crew can work in desktop and phone apps (`ez-desktop`, `ez-phone`). |
| v1.0 | Stable | Tested terminal list (including tmux and ssh), accessible high-contrast look, frozen config schema with a semver promise, CI action, complete docs. |

## Phase 4 · Mobile and remote (later, after desktop)

- Pairing over LAN or Tailscale first, then a self-hostable relay.
- Native SwiftUI (iPhone) and Compose (Android) apps to approve, review diffs and steer the crew.

**Exit criteria:** native mobile genuinely outperforms terminal SSH workflows on real tasks.

## Phase 5 · Sync and teams (later)

- Encrypted vault sync across machines.
- Shared crews, skills and policies for teams.

## Promises

- **Free and open.** MIT licensed and supported by sponsors. Nothing in the product is held back for money.
- **Direct and local first.** Sessions, keys and optional memory stay on your machine. Prompts go straight to your chosen provider, or never leave your machine on a local model.
- **No default telemetry.** Nothing is sent unless you choose. Crash reports stay local and are shown in full before offering to send.
- **Measured speed.** From v0.1, `ez-bench` tracks startup, key latency, idle memory, pass rate and tokens on every release.
- **Recorded demos.** Release demos are recorded from the real CLI with VHS.
