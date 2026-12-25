# Roadmap

Terminal first. Then desktop. Mobile later.

ezCODE ships in phases. Each phase moves forward when it passes its exit criteria, not on an arbitrary date.

## Phase 0 · Foundations (done)

- Cargo workspace in four layers with enforced boundaries, lints and repository checks.
- Protocol events and generated JSON Schema.
- Landing page.

**Exit criteria:** checks are green on the workspace, the site is up, and M1 task cards are ready for contributors.

## Phase 1 · Terminal (now)

| Release | Name | Ships |
|---|---|---|
| v0.1 | The core | `ez` in any folder: native Rust binary, adaptive compact-to-wide terminal UI (Ask, Build, Auto and Bypass modes, several sessions side by side, steering a running turn), intro, quick start and onboarding. Direct API and local providers (Ollama, LM Studio), one searchable list of models, and switching the model mid-session with `/models`. Read, edit, write, shell, search, web and git tools. Permission prompts, a sandbox for commands (macOS first), diff viewer and per-turn rewind. `SKILL.md` skills. Sessions, usage and context screens, settings, keys screen. A local background server that finishes running turns after the terminal closes. Print (`-p`) and `--json` modes, `ez doctor`, `ez update`, import from other tools. `ez-bench`, a tool in this repository, compares `ez` side by side with Codex, Claude Code and opencode. Signed macOS and Linux builds. |
| v0.2 | Your crew | Lead, named roles with their own model/tools/rules, helpers, crew channel, missions, Lead and workers model set, Plan mode, the sandbox on Linux (Landlock/seccomp), approvals queue, worktree merge conflict handling. Model routing, verify loop with LSP diagnostics, MCP client, hooks, custom commands. |
| v0.3 | Remembers you | Optional memory, off until turned on: plain-Markdown vault that opens in Obsidian, editable taste learning, cited recall, memory providers. New skills learned from work. OS schedules and inbox. Browser use (`ez-browser`). |
| v0.4 | Make it yours | Themes, loader packs, scripts and WebAssembly plugins, keymap presets, and ezHub (a GitHub-based index of community skills, roles and plugins). Editors through ACP. The crew can work in desktop and phone apps (`ez-desktop`, `ez-phone`). |
| v1.0 | Stable | Windows on par, tested terminal list (including tmux and ssh), accessible high-contrast look, frozen config schema with a semver promise, CI action, complete docs. |

**Exit criteria:** outside users run `ez` daily and file real issues; the alpha group goes a week without a crash report; install takes under a minute.

## Phase 2 · Desktop (next, after the terminal)

- `ez-server`: the background server from v0.1 gains a local HTTP and WebSocket API with typed contracts.
- Desktop app for macOS, Windows and Linux: many sessions at once, crew status, diff review and approve, vault side panel.
- CLI and desktop share live sessions.

**Exit criteria:** desktop covers every CLI workflow, opens in under a second, and continues live terminal sessions seamlessly.

## Phase 3 · Mobile and remote (later, after desktop)

- Pairing over LAN or Tailscale first, then a self-hostable relay.
- Native SwiftUI (iPhone) and Compose (Android) apps to approve, review diffs and steer the crew.

**Exit criteria:** native mobile genuinely outperforms terminal SSH workflows on real tasks.

## Phase 4 · Sync and teams (later)

- Encrypted vault sync across machines.
- Shared crews, skills and policies for teams.

## Promises

- **Free and open.** MIT licensed and supported by sponsors. Nothing in the product is held back for money.
- **Direct and local first.** Sessions, keys and optional memory stay on your machine. Prompts go straight to your chosen provider, or never leave your machine on a local model.
- **No default telemetry.** Nothing is sent unless you choose. Crash reports stay local and are shown in full before offering to send.
- **Measured speed.** From v0.1, `ez-bench` tracks startup, key latency, idle memory, pass rate and tokens on every release.
- **Recorded demos.** Release demos are recorded from the real CLI with VHS.
