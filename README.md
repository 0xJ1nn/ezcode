<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg">
    <img src="assets/wordmark-light.svg" alt="ezCODE" height="64">
  </picture>
</p>

<p align="center"><b>Any model. Any crew. Any device.</b><br>An open-source AI coding tool for the terminal, written in Rust. It is being built to run the model you choose, call in a crew when a task needs one, and remember how you work only if you ask it to.</p>

<p align="center">
  <a href="https://github.com/0xJ1nn/ezcode/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/0xJ1nn/ezcode/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="docs/roadmap.md"><img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-5B8CFF?style=flat-square&labelColor=050505"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-F4F4F4?style=flat-square&labelColor=050505">
</p>

<p align="center">
  <img src="assets/hero.svg" alt="The ezCODE mark, a cube with a raised corner, rotating in ASCII" width="560">
</p>

> [!NOTE]
> ezCODE is in development and has no release yet. Star the repo or watch releases to hear about v0.1. Everything below marked *planned* does not exist yet.

## Why

The right model for each job, a spending limit you set, and work that is checked before you see it. That is the aim; nothing below has been released yet.

| | |
|---|---|
| **Freedom** | Frontier, open-weight, free or local models, switched at any time, even mid-session. No ezCODE server sits in between: what you send goes straight to the model's provider, and with a local model it stays on your machine. MIT licensed. |
| **Productivity** | Work with one model, or let a lead call in a crew: scouts read, a builder writes, then a tester and a reviewer check the result, each on the model you choose. You approve what matters. |
| **Speed** | One native binary. The targets: a first frame in under 50 ms, every key on screen within a frame, and an idle CPU near zero. Lean prompts and caching so the same work costs fewer tokens. |
| **Ecosystem** | Skills, MCP servers, hooks and plugins you can share. Optional memory in plain Markdown that opens in Obsidian. Terminal first, then desktop; phone is on hold. |

## Install

*Planned for v0.1.* `ez` is a single native binary for macOS and Linux, with Windows by v1.0. It will install from npm, which only downloads the right binary, or from a signed installer. The install command will be here when v0.1 ships.

## What it will do

| Feature | What it means | Arrives |
|---|---|---|
| Any model | Anthropic, OpenAI, Google, OpenRouter, DeepSeek, Moonshot, Zhipu and more, and local models through Ollama or LM Studio. Model sets such as Free only and Local only. Switch at any time | v0.1 |
| Terminal UI | A full-screen terminal app you can click or drive by keys, with live 3D ASCII loaders that show what is happening | v0.1 |
| Safe by default | Ask and Build modes, a diff viewer, and rewind for any turn | v0.1 |
| Plan and Auto | Approve a plan before work starts, or let it run inside the sandbox | v0.2 |
| Scriptable | `ez -p "task"` and `--json` for scripts and CI | v0.1 |
| The crew | A lead you talk to, and roles with their own model, tools and rules that it calls in, as many as you want: scouts look, builders write, then testers and reviewers check | v0.2 |
| Memory, if you want it | Off until you turn it on. What ezCODE learns, including your taste, is Markdown you can read, edit and undo. Bring your own memory provider | v0.3 |
| Schedules and skills | Run work on a schedule; reusable know-how in the open `SKILL.md` format | v0.3 |
| Make it yours | Themes, loader packs, scripts, WebAssembly plugins and MCP servers, shared through ezHub; editors through ACP | v0.4 |

## Demos

Demos are recorded from the real CLI with [VHS](https://github.com/charmbracelet/vhs) and regenerated on every release. The tapes are in [`demos/`](demos/); the first recordings land with v0.1.

## Roadmap

Terminal first. Then every screen. Each phase ships only when it passes its exit test.

| Phase | What ships | Status |
|---|---|---|
| 0 · Foundations | Cargo workspace, checks, protocol, landing page | **now** |
| 1 · Terminal | v0.1 any model · v0.2 your crew · v0.3 remembers you · v0.4 make it yours · v1.0 stable | next |
| 2 · Desktop | Many sessions, a crew you can watch think, diff review; macOS, Windows, Linux | later |
| 3 · Mobile | Approve, review and steer from your phone | on hold until it beats what exists |
| 4 · Sync and teams | Optional encrypted sync and shared crews; the core stays free | later |

The full roadmap, with each phase's exit test: [`docs/roadmap.md`](docs/roadmap.md).

## How it is built

ezCODE is one Cargo workspace of small crates in four layers, built into a single `ez` binary. The terminal UI is [ratatui](https://ratatui.rs) on crossterm.

```
surfaces    ez · ez-tui · ez-server · site
features    ez-crew · ez-memory · ez-skills · ez-ext · ez-motion · ez-lsp · ez-index · ez-bench
engine      ez-core · ez-models · ez-tools · ez-sandbox
contracts   ez-protocol
```

Details and the reasons behind them: [`docs/architecture.md`](docs/architecture.md).

## Contributing

ezCODE is built in the open from the first commit, by people and by coding agents working from the same rules.

- Pick a card in [`docs/tasks/`](docs/tasks/) marked `ready`.
- Read [`AGENTS.md`](AGENTS.md): the house rules, for humans and models alike.
- Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup and the PR checklist.
- Words matter: the people-like parts of ezCODE are the crew, so product text never says agent or bot.

Every rule has a check behind it, so CI tells you what is wrong before a reviewer has to.

## Security

Report vulnerabilities privately. See [`SECURITY.md`](SECURITY.md).

## License

The code is [MIT](LICENSE). The ezCODE name and logo are not covered by the code license; see [`TRADEMARK.md`](TRADEMARK.md).

ezCODE's model layer learns from [pi](https://github.com/earendil-works/pi) by Earendil Inc., MIT licensed. Any file ported from it says so and keeps pi's license notice.
