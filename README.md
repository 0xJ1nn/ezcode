<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg">
    <img src="assets/wordmark-light.svg" alt="ezCODE" height="64">
  </picture>
</p>

<p align="center"><b>Any model. Any agent. Any device.</b><br>An open-source coding agent that runs the model you choose, works as a crew, and remembers how you work.</p>

<p align="center">
  <a href="https://github.com/0xJ1nn/ezcode/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/0xJ1nn/ezcode/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="docs/roadmap.md"><img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="https://github.com/earendil-works/pi"><img alt="Built on pi" src="https://img.shields.io/badge/built%20on-pi-F4F4F4?style=flat-square&labelColor=050505"></a>
</p>

<p align="center">
  <img src="assets/hero.svg" alt="The ezCODE mark, a cube with a raised corner, rotating in ASCII" width="560">
</p>

> [!NOTE]
> ezCODE is in development and has no release yet. Star the repo or watch releases to hear about v0.1. Everything below marked *planned* does not exist yet.

## Why

Every coding agent today makes you give something up: the model, the memory, the speed or the device. ezCODE is built so you do not have to.

| | |
|---|---|
| **Freedom** | Frontier, open-weight or local models through one login. Your code, keys and memory stay on your machine. MIT licensed. |
| **Productivity** | A crew, not a chatbot: a planner, a builder, a reviewer and a tester, each with its own model and rules, working in parallel. You approve what matters. |
| **Ecosystem** | Skills, profiles and extensions you can share. Memory in plain Markdown that opens in Obsidian. Terminal first, then desktop and phone. |

## Install

*Planned for v0.1.* The `ez` command will install from npm:

```sh
npm install -g ezcode
ez
```

## What it will do

| Feature | What it means | Arrives |
|---|---|---|
| Any model | Anthropic, OpenAI, Google, OpenRouter, and local models through Ollama or LM Studio | v0.1 |
| Terminal UI | Chat, live thinking states and 3D ASCII loaders that show what the agent is doing | v0.1 |
| Scriptable | `ez -p "task"` and `--json` for scripts and CI | v0.1 |
| Profiles and crews | Named agents with their own model, tools and rules, running in parallel with handoff | v0.2 |
| Approvals | Permission modes and plan mode, so nothing runs that you did not allow | v0.2 |
| Vault memory | What ezCODE learns is Markdown you can read, edit and keep | v0.3 |
| Skills | Reusable know-how in the open `SKILL.md` format | v0.3 |
| Extensions | Tools, themes, loader packs and MCP servers, shared through ezHub | v0.4 |

## Demos

Demos are recorded from the real CLI with [VHS](https://github.com/charmbracelet/vhs) and regenerated on every release. The tapes are in [`demos/`](demos/); the first recordings land with v0.1.

## Roadmap

Terminal first. Then every screen. Each phase ships only when it passes its exit test.

| Phase | What ships | Status |
|---|---|---|
| 0 · Foundations | Monorepo, CI gates, protocol, landing page | **now** |
| 1 · CLI | v0.1 any model · v0.2 any agent · v0.3 memory · v0.4 extensions · v1.0 stable | next |
| 2 · Desktop | Many sessions, agents you can watch think, diff review; macOS, Windows, Linux | later |
| 3 · Mobile | Approve, review and steer from your phone | on hold until it beats what exists |
| 4 · Sync and teams | Optional encrypted sync and shared crews; the core stays free | later |

The full roadmap, with each phase's exit test: [`docs/roadmap.md`](docs/roadmap.md).

## How it is built

ezCODE is a TypeScript monorepo of small packages in four layers, on top of the [pi](https://github.com/earendil-works/pi) engine packages for model access, the agent runtime and the terminal renderer. Each pi package sits behind exactly one ezCODE adapter, so upstream fixes come for free and the rest of the code never depends on pi directly.

```
surfaces    cli · tui · server · desktop · site
features    agents · memory · skills · extensions · motion
engine      core · models · tools
contracts   protocol
```

Details and the reasons behind them: [`docs/architecture.md`](docs/architecture.md).

## Contributing

ezCODE is built in the open from the first commit, by people and by coding agents working from the same rules.

- Pick a card in [`docs/tasks/`](docs/tasks/) marked `ready`.
- Read [`AGENTS.md`](AGENTS.md): the house rules, for humans and models alike.
- Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup and the PR checklist.

Every rule has a check behind it, so CI tells you what is wrong before a reviewer has to.

## Security

Report vulnerabilities privately. See [`SECURITY.md`](SECURITY.md).

## License

The code is [MIT](LICENSE). The ezCODE name and logo are not covered by the code license; see [`TRADEMARK.md`](TRADEMARK.md).

ezCODE is built on [pi](https://github.com/earendil-works/pi) by Earendil Inc., MIT licensed.
