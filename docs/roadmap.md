# Roadmap

Terminal first. Then every screen.

ezCODE ships in phases. Each phase has an exit test, and nothing moves to the next phase on a date, only on the test.

## Phase 0 · Foundations (now)

- This public repo, with its rules, CI gates and task cards.
- The monorepo on top of pi's engine packages.
- The landing page.

**Exit test:** CI is green on the skeleton, the site is up, and ten task cards are ready for contributors.

## Phase 1 · CLI (next)

| Release | Name | Ships |
|---|---|---|
| v0.1 | Any model | `ez` in any folder. Frontier, open-weight and local models (Ollama, LM Studio). Read, edit, write, shell and search tools. `AGENTS.md` support. Resumable sessions. The terminal UI with live thinking states. Print and JSON modes for scripts. |
| v0.2 | Any agent | Profiles (planner, builder, reviewer, tester) with their own model and rules. Crews that run in parallel and hand off. Approvals and permission modes. Plan mode. |
| v0.3 | Remembers you | A plain-Markdown vault that opens in Obsidian. Learnings saved per project and recalled with citations. Skills in the open `SKILL.md` format. |
| v0.4 | Make it yours | Extensions and packages, themes, loader packs, an MCP client, and ezHub: a free, GitHub-based index of community skills and profiles. |
| v1.0 | Stable | npm, Homebrew, a one-line installer and Windows. A docs site. A stable config and extension API with a semver promise. |

**Exit test:** people we have never met use it daily and file real issues; the alpha group goes a week without a crash report; installing takes under a minute.

## Phase 2 · Desktop (later)

- `ez server`: the same engine behind a local HTTP and WebSocket API with typed contracts.
- A desktop app for macOS, Windows and Linux: many sessions at once, agents you can watch think, diff review and approve, the vault in a side panel.
- The CLI and the desktop app share live sessions.

**Exit test:** everything the CLI does, the desktop does; it opens in under a second; a session started in the terminal continues on the desktop.

## Phase 3 · Mobile and remote (on hold)

- Pairing over your own network or Tailscale first, then a self-hostable relay.
- Native apps: SwiftUI on iPhone, Compose on Android.
- Approve, review diffs, steer agents, notifications.

**Exit test:** in a side-by-side run of ten real tasks, it is better on a phone than the mobile options of the leading coding agents. Until then it stays on hold.

## Phase 4 · Sync and teams (later)

- Encrypted vault sync across machines.
- Shared crews, skills and policies for teams.

## Promises

- **Free and open.** The core stays MIT licensed. Paid features, if any, are hosting and convenience, never a locked engine.
- **Local first.** Your code, keys and memory stay on your machine unless you choose otherwise.
- **No silent telemetry.** Usage data is off by default, opt-in, and its payload is documented.
- **Demos, not promises.** Every release ships with recorded terminal demos of the real build.
