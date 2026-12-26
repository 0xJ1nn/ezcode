# Task cards

Every piece of planned work is a card: one Markdown file, small enough for one PR, written so that a person or a model can finish it without asking anything else. Cards are the only planning documents in this repo.

## Picking a card

1. Choose a card with `status: ready` whose `depends_on` cards are all `done`.
2. Comment on its issue to claim it, then follow [`AGENTS.md`](../../AGENTS.md), "How to work".
3. In your PR, set the card's `status` to `done`. A card is finished when that PR merges.

## Statuses

| Status | Meaning |
|---|---|
| `draft` | Being written. Do not start it. |
| `ready` | Complete and unblocked once its dependencies are done. |
| `doing` | Claimed in its issue. |
| `done` | Merged. The card stays as the record of what was asked. |

## Sizes

`S` is under 150 changed lines, `M` under 400. Anything bigger is split before it becomes `ready`.

## Writing a card

Copy [`TEMPLATE.md`](TEMPLATE.md) to `EZ-<next number>-<two-or-three-words>.md`. A card is `ready` only when:

- **Files** lists every file to create or change, and nothing outside them is needed;
- **Acceptance** is a list of checks someone can run, not opinions;
- **Out of scope** names what a keen contributor might add but should not.

## Index

| Card | Milestone | Crate | Size | Status |
|---|---|---|---|---|
| [EZ-015](EZ-015-cargo-workspace.md) Cargo workspace and cargo xtask | M0 | repo | M | done |
| [EZ-016](EZ-016-layer-check.md) layer check | M0 | repo | S | done |
| [EZ-017](EZ-017-rust-ci.md) Rust gates in CI | M0 | repo | M | done |
| [EZ-018](EZ-018-git-hooks.md) git hooks and commit messages | M0 | repo | S | done |
| [EZ-019](EZ-019-protocol-events.md) protocol events | M0 | ez-protocol | M | done |
| [EZ-020](EZ-020-crate-skeletons.md) M1 crate skeletons and `ez --version` | M0 | repo | M | done |
| [EZ-021](EZ-021-fake-provider.md) fake model provider | M1 | ez-models | S | done |
| [EZ-022](EZ-022-openai-compatible.md) OpenAI-compatible streaming | M1 | ez-models | M | done |
| [EZ-023](EZ-023-read-tool.md) read tool | M1 | ez-tools | S | done |
| [EZ-024](EZ-024-motion-frames.md) first loaders | M1 | ez-motion | M | done |
| [EZ-025](EZ-025-tui-looks.md) TUI kit and looks | M1 | ez-tui | M | done |
| [EZ-026](EZ-026-tool-results.md) tool calls and results in a request | M1 | ez-models | M | done |
| [EZ-027](EZ-027-write-tool.md) write tool | M1 | ez-tools | M | done |
| [EZ-028](EZ-028-edit-tool.md) edit tool | M1 | ez-tools | M | done |
| [EZ-029](EZ-029-search-tool.md) search tool | M1 | ez-tools | M | done |
| [EZ-030](EZ-030-shell-tool.md) shell tool | M1 | ez-tools | M | done |
| [EZ-031](EZ-031-windows-build.md) build and key handling on Windows | M1 | repo | M | done |
| [EZ-032](EZ-032-windows-paths.md) normalize Windows paths in permission rules | M1 | ez-core | M | done |
| [EZ-033](EZ-033-windows-home.md) one home folder helper for Windows | M1 | ez-models | M | done |
| [EZ-034](EZ-034-windows-keys.md) save keys in Windows Credential Manager | M1 | ez-core | M | done |
| [EZ-035](EZ-035-windows-system.md) clipboard, browser and clock on Windows | M1 | ez | M | done |
| [EZ-036](EZ-036-windows-shell.md) run commands in PowerShell on Windows | M1 | ez-tools | M | done |
| [EZ-037](EZ-037-windows-install.md) install and update ez on Windows | M1 | ez | M | done |
| [EZ-038](EZ-038-windows-server.md) run the background server on Windows | M1 | ez | M | done |
| [EZ-039](EZ-039-windows-checks.md) pass the checks and release check on Windows | M1 | xtask | M | done |
| [EZ-040](EZ-040-windows-docs.md) name Windows support in the public docs | M1 | repo | S | ready |
