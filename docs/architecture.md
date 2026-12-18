# Architecture

ezCODE is a TypeScript monorepo of small npm workspaces. Each package has one job, a public `index.ts`, and its own `AGENTS.md`. This page explains the shape and the reasons for it; the rules themselves are in [`AGENTS.md`](../AGENTS.md).

## Layers

```
4  surfaces    cli · tui · server · apps/desktop · site
3  features    agents · memory · skills · extensions · motion
2  engine      core · models · tools
1  contracts   protocol
```

Imports point down only, and a package is reached only through its `index.ts`. dependency-cruiser enforces both. The point is that any one package can be understood, tested and changed by reading it and the layers below it, which keeps each task small enough for one person or one model.

## Packages

| Package | Layer | Job | Arrives |
|---|---|---|---|
| `protocol` | 1 | Zod schemas and inferred types for events, messages, config and the server wire format | M0 |
| `models` | 2 | Provider login, model catalog and streaming, as a thin adapter over `pi-ai`; local models through Ollama and LM Studio | M1 |
| `core` | 2 | Sessions, the turn loop over `pi-agent-core`, permissions, config loading, the event bus | M1 |
| `tools` | 2 | `read`, `write`, `edit`, `shell`, `search`; each tool is one file with its schema and tests | M1 |
| `motion` | 3 | The loader library: ASCII 3D, spinners, scenes, progress, as pure frame functions | M1 |
| `tui` | 4 | The terminal UI on `pi-tui`: chat, agents pane, log, prompt, themes | M1 |
| `cli` | 4 | The `ez` binary: commands, flags, print and JSON modes | M1 |
| `agents` | 3 | Profiles, crews, handoff, approvals, plan mode | M2 |
| `memory` | 3 | The Markdown vault, learnings, recall with citations | M3 |
| `skills` | 3 | `SKILL.md` discovery, loading and install | M3 |
| `extensions` | 3 | Extension API, packages, themes, loader packs, MCP client | M4 |
| `server` | 4 | Local HTTP and WebSocket API over `core`, for desktop and later mobile | M6 |
| `apps/desktop` | 4 | The desktop app | M6 |

## Built on pi

[pi](https://github.com/earendil-works/pi) already ships a multi-provider model API, an agent runtime and a fast terminal UI library as separate MIT-licensed npm packages. ezCODE depends on them instead of forking them:

| pi package | Used by | Why |
|---|---|---|
| `@earendil-works/pi-ai` | `models` | One API over OpenAI, Anthropic, Google, local models and more |
| `@earendil-works/pi-agent-core` | `core` | The agent runtime: tool calling and state |
| `@earendil-works/pi-tui` | `tui` | Terminal rendering with differential updates |

Each pi package is imported in exactly one ezCODE package, so upgrading or replacing it touches one folder. Versions are pinned exactly and upgraded one per PR. If upstream ever blocks a feature, that one package is vendored into `vendor/` with a `PATCHES.md` listing every change.

A hard fork would mean maintaining all of pi. Depending on it keeps upstream fixes free and leaves contributors a small, clear surface.

## Data flow of one turn

1. A surface (`cli`, `tui` or `server`) sends a user message to a `core` session.
2. `core` loads config, `AGENTS.md` files, the active profile from `agents` and relevant notes from `memory`.
3. `core` runs the turn loop on `pi-agent-core`, streaming through `models`.
4. Tool calls go through `core`'s permission check, then to `tools` or an extension.
5. Every step is an event from `protocol` on the event bus. Surfaces render events; they never reach into `core`.
6. At the end of a session, `memory` writes learnings to the vault.

Because surfaces only consume `protocol` events, the terminal, the desktop app and a phone can all show the same session.

## Where things are decided

- **Rules:** [`AGENTS.md`](../AGENTS.md) and each package's `AGENTS.md`.
- **What to build next:** [`docs/tasks/`](tasks/).
- **Where the product is going:** [`docs/roadmap.md`](roadmap.md).
