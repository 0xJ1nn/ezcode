<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg">
    <img src="assets/wordmark-light.svg" alt="ezCODE" height="64">
  </picture>
</p>

<p align="center"><b>Rust like Codex. Open like opencode. Runs a crew.</b><br>An open-source AI coding CLI written in Rust: no Node or Bun runtime, split-pane to full-cockpit layout, in-loop verification, enforced spending caps, OS sandboxing, and optional Markdown memory.</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="docs/roadmap.md"><img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-5B8CFF?style=flat-square&labelColor=050505"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-F4F4F4?style=flat-square&labelColor=050505">
</p>

<p align="center">
  <img src="assets/hero.svg" alt="The ezCODE mark, a cube with a raised corner, rotating in ASCII" width="560">
</p>

> [!NOTE]
> ezCODE is in development and has no release yet. Currently `ez` only supports `--version`; every other command exits `2`. Star the repo or watch releases to hear about v0.1.

## Why

| | |
|---|---|
| **Speed** | Single native Rust binary with no Node or Bun runtime and no required background daemon. v0.1 targets: first frame under 50 ms, key-to-screen under 16 ms, idle RAM under 80 MB — measured side by side against Codex, Claude Code and opencode in `ez bench`. |
| **Adaptive layout** | Narrow 80-column split shows transcript and prompt only. Widen the terminal and crew, tasks, diffs and context open beside your work. Adapts automatically and stays user-configurable. |
| **Reliability** | Type checks, tests and a reviewer run before work is called done. One enforced spending limit covers the whole session and crew. Every turn is checkpointed and rewindable. |
| **Ownership** | MIT licensed. No ezCODE proxy server in between. No default telemetry. Plain JSONL logs, JSONC config, Markdown roles and optional Markdown memory. |

## Install

*Planned for v0.1.* `ez` will ship as a single native binary for macOS and Linux, with Windows on par by v1.0. The install command will be added here once v0.1 is published.

## Roadmap

Every row below is **planned** (not yet released). Each phase moves forward when it passes its exit criteria.

| Release | Focus | Ships |
|---|---|---|
| **v0.1 · The core** | `ez` CLI & adaptive TUI | Full-screen terminal UI (compact to wide), Ask, Build, Auto and Bypass modes, several sessions side by side, read/edit/write/search/shell/web/git tools, diff viewer and rewind, AGENTS.md, resumable JSONL sessions, mid-session `/model` switching, `ez -p` / `--json`, `ez doctor`, `ez update`, import from other tools, `ez bench` and speed targets. Signed macOS and Linux builds. |
| **v0.2 · Your crew** | Multi-role execution | Lead, roles with their own model/tools/rules, helpers, crew channel, missions, Plan mode, sandbox (Seatbelt, Landlock/seccomp), verify loop with LSP diagnostics, enforced budgets, MCP client, hooks, custom commands. |
| **v0.3 · Remembers you** | Optional memory & automation | Markdown vault (off until turned on) that opens in Obsidian, editable taste learning, cited recall, memory providers, `SKILL.md` skills, OS-scheduled runs and inbox, browser use (`ez-browser`). |
| **v0.4 · Make it yours** | Extensibility & editors | Themes, loader packs, scripts and WebAssembly plugins, keymap presets, ezHub index, editors through ACP, desktop and phone use (`ez-desktop`, `ez-phone`). |
| **v1.0 · Stable** | Production readiness | Windows on par, tested terminal matrix (including tmux and ssh), accessible high-contrast look, frozen config schema with semver promise, CI action, complete docs. |

| Phase | Scope | Status |
|---|---|---|
| 0 · Foundations | Cargo workspace, checks, protocol, landing page | **now** |
| 1 · Terminal | v0.1 through v1.0 above | in progress (engine tools and protocol started) |
| 2 · Desktop | `ez-server` + native desktop app sharing live sessions (macOS, Windows, Linux) | later |
| 3 · Mobile | Native iPhone and Android approval and diff review | on hold |
| 4 · Sync and teams | Optional encrypted vault sync and shared crews/policies (MIT, free) | later |

Full exit criteria: [`docs/roadmap.md`](docs/roadmap.md).

## Demos

Demo tapes live in [`demos/`](demos/) and are recorded from the real CLI with [VHS](https://github.com/charmbracelet/vhs). Recordings land with v0.1.

## Architecture

One Cargo workspace of small crates in four layers, enforced by `cargo xtask layers`. Today `ez-protocol`, `ez-models` (OpenAI-compatible streaming and fake provider), `ez-tools` (`read`, `write`, `edit`, `search`, Unix `shell`) and `xtask` contain real code; `ez-core`, `ez-motion` and `ez-tui` are skeletons, and `ez` prints only `--version`.

```
4  surfaces    ez (stub) · ez-tui (stub) · ez-server (planned) · site
3  features    ez-motion (stub) · ez-crew · ez-memory · ez-skills · ez-ext · ez-lsp · ez-index · ez-bench (planned)
2  engine      ez-models · ez-tools · ez-core (stub) · ez-sandbox (planned)
1  contracts   ez-protocol
```

Details: [`docs/architecture.md`](docs/architecture.md).

## Contributing

Read [`AGENTS.md`](AGENTS.md) and [`CONTRIBUTING.md`](CONTRIBUTING.md). Product text uses **crew** words (`crew`, `crew member`, `role`, `lead`, `helper`) for ezCODE's own workers, never `agent` or `bot`.

## Security

Report vulnerabilities privately. See [`SECURITY.md`](SECURITY.md).

## License

The code is [MIT](LICENSE). The ezCODE name and logo are covered separately in [`TRADEMARK.md`](TRADEMARK.md).

`ez-models`'s Chat Completions handling learns from [pi](https://github.com/earendil-works/pi) by Earendil Inc. (MIT). Ported files name their upstream path and commit; notices are kept in [`docs/third-party.md`](docs/third-party.md).
