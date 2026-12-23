<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg">
    <img src="assets/wordmark-light.svg" alt="ezCODE" height="64">
  </picture>
</p>

<p align="center"><b>Rust like Codex. Open like opencode. Runs a crew.</b><br>An open-source AI coding CLI written in Rust: no Node or Bun runtime, several sessions side by side, a sandbox for commands on macOS, and rewind for files and conversation. The crew is planned for v0.2.</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="docs/roadmap.md"><img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-5B8CFF?style=flat-square&labelColor=050505"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-F4F4F4?style=flat-square&labelColor=050505">
</p>

<p align="center">
  <img src="assets/hero.svg" alt="The ezCODE mark, a cube with a raised corner, rotating in ASCII" width="560">
</p>

> [!NOTE]
> ezCODE is in development and has no release yet. The terminal app works from source; what is left for v0.1 is in the [roadmap](docs/roadmap.md). Star the repo or watch releases to hear about v0.1.

## Why

| | |
|---|---|
| **Speed** | A single native Rust binary with no Node or Bun runtime. Every change is checked against four targets: the first frame in under 50 ms, a key on the screen in under 16 ms, under 1% CPU while `ez` waits, and under 80 MB of memory with a long session open. |
| **Adaptive layout** | A narrow terminal shows the conversation and the prompt. In a wider one, sessions, the to-do list and changed files open beside your work. You can turn each side panel on or off. |
| **Reliability** | Every turn can be rewound, files and conversation together, also what a command changed. A dropped request is sent again, and a session can be resumed after a crash. |
| **Ownership** | MIT licensed. No ezCODE proxy server in between. No default telemetry. Plain JSONL logs and JSONC config. |

## Install

*Planned for v0.1.* `ez` will ship as a single native binary for macOS and Linux, with Windows on par by v1.0. The install command will be added here once v0.1 is published.

## Roadmap

No row below is released yet. Each phase moves forward when it passes its exit criteria.

| Release | Focus | Ships |
|---|---|---|
| **v0.1 · The core** | `ez` CLI & adaptive TUI | Full-screen terminal UI (compact to wide), Ask, Build, Auto and Bypass modes, a sandbox for commands (macOS first), several sessions side by side, read/edit/write/search/shell/web/git tools, `SKILL.md` skills, diff viewer and rewind, AGENTS.md, resumable JSONL sessions, a background server that finishes running turns after the terminal closes, switching the model mid-session with `/models`, `ez -p` / `--json`, `ez doctor`, `ez update`, import from other tools. Speed targets checked on every change. Signed macOS and Linux builds. |
| **v0.2 · Your crew** | Multi-role execution | Lead, roles with their own model/tools/rules, helpers, crew channel, missions, Plan mode, the sandbox on Linux (Landlock/seccomp), verify loop with LSP diagnostics, MCP client, hooks, custom commands. |
| **v0.3 · Remembers you** | Optional memory & automation | Markdown vault (off until turned on) that opens in Obsidian, editable taste learning, cited recall, memory providers, new skills learned from work, OS-scheduled runs and inbox, browser use (`ez-browser`). |
| **v0.4 · Make it yours** | Extensibility & editors | Themes, loader packs, scripts and WebAssembly plugins, keymap presets, ezHub index, editors through ACP, desktop and phone use (`ez-desktop`, `ez-phone`). |
| **v1.0 · Stable** | Production readiness | Windows on par, tested terminal matrix (including tmux and ssh), accessible high-contrast look, frozen config schema with semver promise, CI action, complete docs. |

| Phase | Scope | Status |
|---|---|---|
| 0 · Foundations | Cargo workspace, checks, protocol, landing page | done |
| 1 · Terminal | v0.1 through v1.0 above | **now** (the terminal app and the background server are built; benchmark tasks in real repositories and the release itself remain) |
| 2 · Desktop | `ez-server` + native desktop app sharing live sessions (macOS, Windows, Linux) | next, after the terminal |
| 3 · Mobile | Native iPhone and Android approval and diff review | later, after desktop |
| 4 · Sync and teams | Optional encrypted vault sync and shared crews/policies (MIT, free) | later |

Full exit criteria: [`docs/roadmap.md`](docs/roadmap.md).

## Demos

Demo tapes live in [`demos/`](demos/) and are recorded from the real CLI with [VHS](https://github.com/charmbracelet/vhs). Recordings land with v0.1.

## Architecture

One Cargo workspace of small crates in four layers, enforced by `cargo xtask layers`. Crates marked *planned* do not exist yet.

```
4  surfaces    ez · ez-tui · site · ez-server (planned)
3  features    ez-motion · ez-skills · ez-bench · ez-crew, ez-memory, ez-ext, ez-lsp, ez-index (planned)
2  engine      ez-models · ez-tools · ez-core · ez-sandbox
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
