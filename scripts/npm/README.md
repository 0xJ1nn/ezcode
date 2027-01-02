# ezCODE

The fast, lightweight coding CLI that's packed with features: a task in every tab, work that finishes in the background, steering and diff review. One native Rust program, MIT licensed.

```sh
npm install -g ezcode-cli
```

Then open a project and run `ez`. It works with your own API key (Anthropic, OpenAI, Google, Mistral, DeepSeek, OpenRouter, Amazon Bedrock and more), ChatGPT OAuth sign-in (`ez login openai`), or local models (Ollama, LM Studio), without an ezCODE account and without telemetry.

## What it does

- **A task in every tab.** Run several sessions side by side, each with its own queue and status.
- **Steer a running task,** or quit and let it finish in the background.
- **Review every change.** `/diff` goes through changes file by file.
- **Permission modes and sandbox.** Plan, Ask, Build, Auto and Bypass, with deny rules enforced in all five. Command sandbox on macOS and on Linux with `bubblewrap`.
- **Connected to your tools and editor.** MCP servers with OAuth sign-in, hooks, skills (`ez skills add`), LSP code checks, `ez browser`, and `ez acp` for Zed and JetBrains IDEs.
- **Works with scripts.** `ez -p "<prompt>"` prints one reply; `ez --json "<prompt>"` streams JSON events; `ez -i "<message>"` opens the interactive app with an initial message.
- **Rewind files and chat together,** including what shell commands changed.

## Install

npm installs the native program for macOS and Linux (ARM, Intel/AMD) and Windows (Intel/AMD). To update it, run `npm install -g ezcode-cli` again.

To run without Node.js (and save about 50 ms on each start):

- macOS and Linux: `curl -fsSL https://ezcodeoss.dev/install.sh | sh`
- Windows (PowerShell): `irm https://ezcodeoss.dev/install.ps1 | iex`

## Links

[Website](https://ezcodeoss.dev) · [Docs](https://ezcodeoss.dev/docs/) · [Source and issues](https://github.com/0xJ1nn/ezcode) · [Roadmap](https://github.com/0xJ1nn/ezcode/blob/main/docs/roadmap.md)
