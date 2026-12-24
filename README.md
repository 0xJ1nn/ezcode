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

- **A task in every tab.** Fix a bug in one tab while tests get written in the next. Each tab is a session with its own queue, and it shows whether it is working, needs you or is done.
- **Review every change.** `/diff` goes through the changes file by file. Approve a file, or send it back with a note.
- **Rewind files and chat together.** Pick an earlier message, and the conversation and your project's files go back to it, including what a command changed. [What rewind covers](https://get-ezcode.pages.dev/docs/sessions#rewind)
- **Steer it while it works.** Queue your next message, slip it in before the next step, or stop the step and say it now.
- **Quit, and it finishes the job.** If you quit during a task, `ez` asks whether to finish it in the background or stop it. The result is there when you open the project again.
- **You set how much it may do.** Four modes run from Ask, which checks with you before each change, to Bypass, which never asks. On macOS, Build and Auto run commands in a sandbox by default. [Modes and approvals](https://get-ezcode.pages.dev/docs/modes)
- **Any model, with your own key.** Anthropic, OpenAI, Google, Mistral, DeepSeek, OpenRouter and Amazon Bedrock. Ollama and LM Studio for local models, or any server that speaks the OpenAI chat format. Switch in the middle of a session.
- **Straight to your provider.** Prompts and code go directly to the provider you chose, and with a local model they stay on your machine. There is no account and no telemetry. [Every address it contacts](https://get-ezcode.pages.dev/docs/privacy)
- **Keeps your setup.** It reads `AGENTS.md`, `CLAUDE.md` and the instruction files of Gemini CLI, Codex, opencode, Cursor and GitHub Copilot, and the skills you have in Claude Code, opencode or Cursor.
- **Works in scripts.** `ez -p` prints one reply and exits. `ez --json` streams events, one JSON object per line.

## Fast and light

`ez` is one native Rust program of about 10 MB. While it waits for you it uses 35 MB of memory, background server included.

| Tool | Launch to first letter | Memory | Disk |
|---|---|---|---|
| **ezCODE** | **36 ms** | **35 MB** | **10 MB** |
| Codex | 116 ms | 85 MB | 389 MB |
| omp | 152 ms | 272 MB | 222 MB |
| opencode | 159 ms | 415 MB | 240 MB |
| Claude Code | 203 ms | 164 MB | 348 MB |
| pi | 414 ms | 132 MB | 153 MB |

Measured with [`ez-bench race`](crates/ez-bench) on one Apple M3 Mac on 24 December 2026. Start times are medians of 25. [Versions and method](https://get-ezcode.pages.dev/#rust), [every measurement](crates/ez-bench/results/2026-12-24.json)

## Install

The install command will be here with v0.1. Until then, build `ez` from source on macOS or Linux with git and [rustup](https://rustup.rs):

```sh
git clone https://github.com/0xJ1nn/ezcode.git
cd ezcode
cargo install --locked --path crates/ez
```

The program is about 10 MB on macOS. On Linux it is 10 MB for ARM and 13 MB for Intel and AMD.

Then open a project and run `ez`. The first run walks you through setup, and the [docs](https://get-ezcode.pages.dev/docs/) cover the rest.

## What comes next

- **v0.2:** a crew for bigger jobs, with a lead and named members who each have their own model, tools and rules. Also the sandbox on Linux, Plan mode and MCP.
- **v0.3:** optional memory, schedules and browser use.
- **v0.4:** themes, plugins and editor support.
- **After the terminal:** a desktop app for macOS, Windows and Linux that shares live sessions with it. Mobile comes later.

The [roadmap](docs/roadmap.md) has the details.

## Contributing

Start with [`CONTRIBUTING.md`](CONTRIBUTING.md). [`docs/architecture.md`](docs/architecture.md) explains how the code is laid out. Report security problems in private, as [`SECURITY.md`](SECURITY.md) describes.

## Support the project

ezCODE is MIT licensed, and nothing is held back for money. It is built and maintained by [0xJ1nn](https://github.com/0xJ1nn). [Sponsorship on GitHub](https://github.com/sponsors/0xJ1nn) goes to development, to signing and builds, and to maintenance time.

## License

The code is [MIT](LICENSE). The ezCODE name and logo are covered separately in [`TRADEMARK.md`](TRADEMARK.md).

`ez-models`'s Chat Completions handling learns from [pi](https://github.com/earendil-works/pi) by Earendil Inc. (MIT). Ported files name their upstream path and commit; notices are kept in [`docs/third-party.md`](docs/third-party.md).
