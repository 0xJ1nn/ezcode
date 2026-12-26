<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg">
    <img src="assets/wordmark-light.svg" alt="ezCODE" height="64">
  </picture>
</p>

<p align="center"><b>Speed to do more.</b><br>The fast, lightweight coding CLI that’s packed with features.</p>

<p align="center"><a href="https://get-ezcode.pages.dev">Website</a> · <a href="https://get-ezcode.pages.dev/docs/">Docs</a> · <a href="docs/roadmap.md">Roadmap</a> · <a href="CHANGELOG.md">Changelog</a></p>

<p align="center">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="docs/roadmap.md"><img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-5B8CFF?style=flat-square&labelColor=050505"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-F4F4F4?style=flat-square&labelColor=050505">
</p>

<p align="center">
  <img src="assets/demo.gif" alt="A recording of ez: asked to make orders of exactly 50.00 ship free, it changes one line, adds a test and runs all three tests, which pass. A second tab documents another module meanwhile. Then both changed files are approved in the diff." width="840"><br>
  <sub>A recording of <code>ez</code>. The model’s replies are scripted.</sub>
</p>

> [!NOTE]
> ezCODE is in development and has no release yet. You can [build it from source](#install) today. To hear about v0.1, choose Watch and then Releases.

## What it does

- **A task in every tab.** Run several sessions side by side, each on its own task and with its own queue. Every tab shows whether its session is working, needs your input or is done.
- **Review every change.** `/diff` goes through the changes file by file. Mark files as reviewed, or tell the model what to change.
- **Rewind files and chat together.** Pick an earlier message, and the conversation and your project's files go back to it, including what a command changed. [What rewind covers](https://get-ezcode.pages.dev/docs/sessions#rewind)
- **Steer a running task.** Queue a message for later, have it read before the next step, or interrupt the current step.
- **Quit, and the work continues.** If you quit during a task, `ez` asks whether to finish it in the background or stop it. The result is there the next time you open `ez` in that project.
- **Set the permissions.** Four modes range from Ask, which requests approval for each change and command, to Bypass, which never asks. On macOS, Build and Auto run commands in a sandbox by default. [Modes and approvals](https://get-ezcode.pages.dev/docs/modes)
- **Use your own key and provider.** Anthropic, OpenAI, Google, Mistral, DeepSeek, OpenRouter, Amazon Bedrock and the other providers of the catalog, local models in Ollama and LM Studio, or a server of your own, set under `providers` in `config.jsonc`. `/models` searches one list of models, and you can switch mid-session.
- **Direct connection to your provider.** Prompts and code go directly to the provider you chose, and with a local model they stay on your machine. There is no account and no telemetry. [Every address it contacts](https://get-ezcode.pages.dev/docs/privacy)
- **Works with your setup.** It reads `AGENTS.md`, `CLAUDE.md` and the instruction files of Gemini CLI, Codex, opencode, Cursor and GitHub Copilot, and the skills you have in Claude Code, opencode or Cursor.
- **Automate with scripts.** `ez -p "<prompt>"` prints one reply and exits; when no prompt is given on the command line, ez reads it from standard input. `ez --json "<prompt>"` streams events, one JSON object per line.

## Fast and light

`ez` is one native Rust program of about 10 MB. While idle, it uses 35 MB of memory, background server included.

| Tool | Launch to first letter | Memory | Disk |
|---|---|---|---|
| **ezCODE** | **28 ms** | **35 MB** | **10 MB** |
| Claude Code | 89 ms | 54 MB | 340 MB |
| Codex | 118 ms | 83 MB | 389 MB |
| omp | 127 ms | 332 MB | 363 MB |
| opencode | 150 ms | 392 MB | 235 MB |
| pi | 231 ms | 101 MB | 125 MB |

Measured with [`ez-bench race`](crates/ez-bench) on one Apple M3 Mac on 24 December 2026. Start times are medians of 25. [Versions and method](https://get-ezcode.pages.dev/#rust), [every measurement](crates/ez-bench/results/2026-12-24.json)

## Install

v0.1 will come with an install command. Until then, build `ez` from source on macOS or Linux with git and [rustup](https://rustup.rs):

```sh
git clone https://github.com/0xJ1nn/ezcode.git
cd ezcode
cargo install --locked --path crates/ez
```

The program is about 10 MB on macOS. On Linux it is 10 MB for ARM and 13 MB for Intel and AMD.

Then run `ez` in a project folder. The first run opens a short setup: the look, a provider and its key, a model, and what `ez` may do on its own. The [docs](https://get-ezcode.pages.dev/docs/) cover the rest.

### Experimental Blood build

An experimental port of `ez` to [Blood](https://github.com/anomalyco/blood) is in progress under [`blood/`](blood/README.md). It builds the `ez-blood` binary and publishes previews tagged `blood-v<version>-preview.<n>`, marked prerelease so the stable `v*` release stays the default. It is not yet at parity with the Rust build; see [blood/README.md](blood/README.md) for what works today.

## What comes next

- **v0.2:** Agentic Crew: a lead divides a large task among named members, each with their own model, tools and rules. Also the sandbox on Linux, Plan mode and MCP.
- **v0.3:** optional memory, schedules and browser use.
- **v0.4:** themes, plugins and editor support.
- **After the terminal:** a desktop app for macOS, Windows and Linux that shares live sessions with it. Mobile comes later.

The [roadmap](docs/roadmap.md) has the details.

## Contributing

Start with [`CONTRIBUTING.md`](CONTRIBUTING.md). [`docs/architecture.md`](docs/architecture.md) explains how the code is laid out. Report security problems in private, as [`SECURITY.md`](SECURITY.md) describes.

## Support the project

ezCODE is free and open source, with no paid version. It is built and maintained by [0xJ1nn](https://github.com/0xJ1nn). [Sponsors](https://github.com/sponsors/0xJ1nn) fund development, signing and builds, and maintenance.

## License

The code is [MIT](LICENSE). The ezCODE name and logo are covered separately in [`TRADEMARK.md`](TRADEMARK.md).

`ez-models`'s Chat Completions handling learns from [pi](https://github.com/earendil-works/pi) by Earendil Inc. (MIT). Ported files name their upstream path and commit; notices are kept in [`docs/third-party.md`](docs/third-party.md).
