<p align="center">
  <a href="https://ezcodeoss.dev"><img src="site/assets/og.jpg" alt="ezCODE. Speed to do more. The fast, lightweight coding CLI that’s packed with features." width="100%"></a>
</p>

<p align="center">An open-source AI coding CLI for your terminal, written in Rust.</p>

<p align="center"><a href="https://ezcodeoss.dev">Website</a> · <a href="https://ezcodeoss.dev/docs/">Docs</a> · <a href="docs/roadmap.md">Roadmap</a> · <a href="CHANGELOG.md">Changelog</a></p>

<p align="center">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5B8CFF?style=flat-square&labelColor=050505"></a>
  <a href="https://github.com/0xJ1nn/ezcode/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/0xJ1nn/ezcode?style=flat-square&labelColor=050505&color=5B8CFF"></a>
  <a href="https://www.npmjs.com/package/ezcode-cli"><img alt="Version on npm" src="https://img.shields.io/npm/v/ezcode-cli?style=flat-square&labelColor=050505&color=5B8CFF"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-F4F4F4?style=flat-square&labelColor=050505">
</p>

```sh
npm install -g ezcode-cli
```

<p align="center">For macOS, Linux and Windows. <a href="#install">Other ways to install</a></p>

## See it in action

<p align="center">
  <img src="assets/demo.gif" alt="A recording of ez: asked to make orders of exactly 50.00 ship free, it changes one line, adds a test and runs all three tests, which pass. A second tab documents another module meanwhile. Then both changed files are approved in the diff." width="840"><br>
  <sub>A recording of <code>ez</code>. The model’s replies are scripted.</sub>
</p>

## Work on several tasks at once

- **A task in every tab.** Run several sessions side by side, each on its own task and with its own queue. Every tab shows whether its session is working, needs your input or is done.
- **Quit, and the work continues.** If you quit during a task, `ez` asks whether to finish it in the background or stop it. The result is there the next time you open `ez` in that project.

## Fast and light

`ez` is one native Rust program. While idle, it uses 35 MB of memory, background server included.

| Tool | Launch to first letter | Memory | Disk |
|---|---|---|---|
| **ezCODE** | **21 ms** | **35 MB** | **11 MB** |
| Claude Code | 92 ms | 55 MB | 340 MB |
| Codex | 118 ms | 74 MB | 389 MB |
| omp | 127 ms | 324 MB | 364 MB |
| opencode | 156 ms | 407 MB | 235 MB |
| pi | 242 ms | 101 MB | 125 MB |

Measured with [`ez-bench race`](crates/ez-bench) on one Apple M3 Mac on 27 December 2026. Start times are medians of 25. [Versions and method](https://ezcodeoss.dev/#rust), [every measurement](crates/ez-bench/results/2026-12-27.json)

## Stay in control of every change

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="assets/shot-diff.webp" alt="The diff viewer of ez: two changed files with their added and removed lines, and keys to approve a file or send it back." width="100%"><br>
      <b>Review every change.</b> <code>/diff</code> goes through the changes file by file. Mark files as reviewed, or tell the model what to change.
    </td>
    <td width="50%" valign="top">
      <img src="assets/shot-steer.webp" alt="A running task in ez: the note Look at checkout first was read before the next step, and the model starts with that file." width="100%"><br>
      <b>Steer a running task.</b> Queue a message for later, have it read before the next step, or interrupt the current step.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="assets/shot-approval.webp" alt="ez asks before it edits a file: it shows the line it wants to change, with the answers allow once, always and no." width="100%"><br>
      <b>Set the permissions.</b> Five modes range from Plan, which changes nothing and shows you a plan first, to Bypass, which never asks. On macOS, and on Linux with bubblewrap, Build and Auto run commands in a sandbox by default. <a href="https://ezcodeoss.dev/docs/modes">Modes and approvals</a>
    </td>
    <td width="50%" valign="top">
      <img src="assets/shot-rewind.webp" alt="The rewind list of ez over a conversation: each earlier message, and what going back to it hides and restores." width="100%"><br>
      <b>Rewind files and chat together.</b> Pick an earlier message, and the conversation and your project’s files go back to it, including what a command changed. <a href="https://ezcodeoss.dev/docs/sessions#rewind">What rewind covers</a>
    </td>
  </tr>
</table>

## Also included

- **Connected to your tools and editor.** Connect [MCP](https://ezcodeoss.dev/docs/tools#mcp) servers (with browser OAuth sign-in and on-demand tool discovery), run [hooks](https://ezcodeoss.dev/docs/tools#hooks) around tools and turns, install [skills](https://ezcodeoss.dev/docs/tools#skills) from git with `ez skills add`, check edits with [language servers](https://ezcodeoss.dev/docs/tools#code-checks), drive Chrome with `ez browser`, and run `ez acp` inside [Zed, JetBrains IDEs and other ACP editors](https://ezcodeoss.dev/docs/editors).
- **Use your own key, ChatGPT account, or local model.** Anthropic, OpenAI (API key or `ez login openai` with ChatGPT OAuth), Google (API key or `ez login google`), Mistral, DeepSeek, OpenRouter, Amazon Bedrock and the other providers of the catalog, local models in Ollama and LM Studio, or a server of your own under `providers` in `config.jsonc`. `/models` searches one list of models, refreshes live (`^r`), and switches mid-session.
- **Faster turns, cleaner transcript.** Safe read-only tools run in parallel, `shell` supports background jobs, compaction prewarms in the background, and consecutive tool calls collapse into one summary line (`^o` to expand).
- **Direct connection to your provider.** Prompts and code go directly to the provider you chose, and with a local model they stay on your machine. There is no account and no telemetry. [Every address it contacts](https://ezcodeoss.dev/docs/privacy)
- **Works with your setup.** It reads `AGENTS.md`, `CLAUDE.md` and the instruction files of Gemini CLI, Codex, opencode, Cursor and GitHub Copilot, and the skills you have in Claude Code, opencode or Cursor.
- **Automate with scripts.** `ez -p "<prompt>"` prints one reply and exits; `ez --json "<prompt>"` streams events, one JSON object per line; `ez -i "<message>"` opens the interactive app with an initial message.

## Install

| System | Command |
|---|---|
| Any, with Node.js 18 or newer | `npm install -g ezcode-cli` |
| macOS and Linux | `curl -fsSL https://ezcodeoss.dev/install.sh \| sh` |
| Windows, in PowerShell | `irm https://ezcodeoss.dev/install.ps1 \| iex` |

There are builds for macOS and Linux on ARM or Intel and AMD, and for Windows on Intel or AMD. The scripts check the SHA-256 digest of the download and put `ez` in `~/.local/bin`, or in the folder that `EZ_INSTALL_DIR` names. npm starts `ez` through Node.js, which adds about 50 ms to each start.

On Linux, saving a provider key with `/login` needs `secret-tool`, from `libsecret-tools` on Debian and Ubuntu or `libsecret` on Fedora and Arch. Without a desktop keyring, export the API key variable of the provider instead.

To build from source, you need git and [rustup](https://rustup.rs):

```sh
git clone https://github.com/0xJ1nn/ezcode.git
cd ezcode
cargo install --locked --path crates/ez
```

On macOS the program is about 11 MB for Apple silicon and 13 MB for Intel. On Linux it is 11 MB for ARM and 14 MB for Intel and AMD.

Then run `ez` in a project folder. The first run opens a short setup on one page: the look, the model with its provider and key, and what `ez` may do on its own. The [docs](https://ezcodeoss.dev/docs/) cover the rest.

## What comes next

- **v0.3:** a native desktop app for macOS, Windows and Linux that shares live sessions with the terminal, together with Agentic Crew: members you make yourself, each with its own model, tools, rules and memory, who check each other's work.
- **v0.4:** optional memory.
- **v0.5:** themes and plugins. Mobile comes later.

The [roadmap](docs/roadmap.md) has the details.

## Contributing

Start with [`CONTRIBUTING.md`](CONTRIBUTING.md). [`docs/architecture.md`](docs/architecture.md) explains how the code is laid out. Report security problems in private, as [`SECURITY.md`](SECURITY.md) describes.

## Support the project

ezCODE is free and open source, with no paid version. It is built and maintained by [0xJ1nn](https://github.com/0xJ1nn). [Sponsors](https://github.com/sponsors/0xJ1nn) fund development, signing and builds, and maintenance.

## License

The code is [MIT](LICENSE). The ezCODE name and logo are covered separately in [`TRADEMARK.md`](TRADEMARK.md).

`ez-models`'s Chat Completions handling learns from [pi](https://github.com/earendil-works/pi) by Earendil Inc. (MIT). Ported files name their upstream path and commit; notices are kept in [`docs/third-party.md`](docs/third-party.md).
