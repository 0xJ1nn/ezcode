# Roadmap

Terminal first. Then every screen.

ezCODE ships in phases. Each phase has an exit test, and nothing moves to the next phase on a date, only on the test.

## Phase 0 · Foundations (now)

- This public repo, with its rules, checks and task cards.
- The Cargo workspace: one crate per job, four layers, every check running locally and in CI.
- The landing page.

**Exit test:** the checks are green on the skeleton, the site is up, and ten task cards are ready for contributors.

## Phase 1 · Terminal (next)

| Release | Name | Ships |
|---|---|---|
| v0.1 | Any model | `ez` in any folder: a full-screen terminal app you can click or drive by keys, with an intro, a quick start and onboarding. Frontier, open-weight, free and local models (Ollama, LM Studio), model sets such as Free only and Local only, and switching model at any time. Read, edit, write, shell, search, web and git tools. Ask and Build modes, permission prompts, a diff viewer and rewind. Sessions, usage and context screens, settings, a loader gallery. Print and JSON modes, `ez doctor`, `ez update`, import from other tools. Signed builds for macOS and Linux. |
| v0.2 | Your crew | The crew goes live: a lead that calls in roles with their own model and rules, as many as you want. Scouts read, builders write, then testers and reviewers check the result; separate pieces of work run side by side. A crew channel, missions, the Lead and workers set, Plan mode, Auto mode inside the sandbox, an approvals queue, merges with conflict handling. Model routing, a verify loop with language-server diagnostics, budgets, the MCP client, hooks, your own commands, the sandbox. |
| v0.3 | Remembers you | Memory, off until you turn it on: a plain-Markdown vault that opens in Obsidian, taste learning you can see and undo, recall with citations, and memory providers. Skills in the open `SKILL.md` format. Schedules and an inbox. Browser use. |
| v0.4 | Make it yours | Themes and loader packs, scripts and WebAssembly plugins, keymap presets, and ezHub: a free, GitHub-based index of community skills, roles and plugins. Editors through ACP. Desktop and phone use. |
| v1.0 | Stable | Windows on par, a tested list of terminals (including tmux and ssh), an accessible look, a frozen config schema with a semver promise, the full loader library, a CI action and complete docs. |

**Exit test:** people we have never met use it daily and file real issues; the alpha group goes a week without a crash report; installing takes under a minute.

## Phase 2 · Desktop (later)

- `ez server`: the same engine behind a local HTTP and WebSocket API with typed contracts.
- A desktop app for macOS, Windows and Linux: many sessions at once, a crew you can watch think, diff review and approve, the vault in a side panel.
- The CLI and the desktop app share live sessions.

**Exit test:** everything the CLI does, the desktop does; it opens in under a second; a session started in the terminal continues on the desktop.

## Phase 3 · Mobile and remote (on hold)

- Pairing over your own network or Tailscale first, then a self-hostable relay.
- Native apps: SwiftUI on iPhone, Compose on Android.
- Approve, review diffs, steer the crew, notifications.

**Exit test:** in a side-by-side run of ten real tasks, it is better on a phone than the mobile options of the leading coding tools. Until then it stays on hold.

## Phase 4 · Sync and teams (later)

- Encrypted vault sync across machines.
- Shared crews, skills and policies for teams.

## Promises

- **Free and open.** Everything is MIT licensed and nothing is held back for money. Sponsors keep it going.
- **Local first.** Sessions, keys and memory are stored on your machine. What a model needs to see goes to the provider you chose; with a local model, nothing leaves.
- **No telemetry.** Nothing is sent unless you say so. A crash writes a local report, and `ez` shows you exactly what is in it before offering to send it.
- **Proven fast.** From v0.1, every release is measured against the speed targets and a benchmark of real tasks, and does not ship if quality drops or tokens rise.
- **Demos, not promises.** Every release ships with recorded terminal demos of the real build.
