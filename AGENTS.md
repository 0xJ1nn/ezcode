# AGENTS.md

Rules for anyone changing this repository: people and coding tools alike, whatever the model or harness. Read this file first, then the `AGENTS.md` of the crate you are working in. Nothing else is required reading.

ezCODE is an open-source AI coding CLI written in Rust: Rust like Codex, open like opencode, runs a crew. It is one Cargo workspace built into the `ez` binary, terminal first, then a desktop app (mobile is on hold).

## Where to look

| You are changing | Read | Lives in |
|---|---|---|
| Event, message, config or wire types | `crates/ez-protocol/AGENTS.md` | `crates/ez-protocol/` |
| Model login, catalog, streaming | `crates/ez-models/AGENTS.md` | `crates/ez-models/` |
| Sessions, the turn loop, permissions, config | `crates/ez-core/AGENTS.md` | `crates/ez-core/` |
| A tool the model can call | `crates/ez-tools/AGENTS.md` | `crates/ez-tools/` |
| The sandbox | `crates/ez-sandbox/AGENTS.md` | `crates/ez-sandbox/` |
| Roles, the crew, hand off, approvals | `crates/ez-crew/AGENTS.md` | `crates/ez-crew/` |
| The Markdown vault, taste and recall | `crates/ez-memory/AGENTS.md` | `crates/ez-memory/` |
| SKILL.md loading | `crates/ez-skills/AGENTS.md` | `crates/ez-skills/` |
| MCP, hooks, scripts, plugins | `crates/ez-ext/AGENTS.md` | `crates/ez-ext/` |
| Loading and thinking animations | `crates/ez-motion/AGENTS.md` | `crates/ez-motion/` |
| The terminal UI | `crates/ez-tui/AGENTS.md` | `crates/ez-tui/` |
| The `ez` command, flags, print and JSON modes | `crates/ez/AGENTS.md` | `crates/ez/` |
| The background server that runs the sessions | `crates/ez-server/AGENTS.md` | `crates/ez-server/` |
| A window's connection to it | `crates/ez-client/AGENTS.md` | `crates/ez-client/` |
| The landing page | this file | `site/` |
| CI, templates, repo checks | ask a maintainer first | `.github/`, `scripts/` |

The crates arrive with their milestones; a row whose crate does not exist yet is a plan. The architecture and why it is shaped this way: [`docs/architecture.md`](docs/architecture.md). Work to do: [`docs/tasks/`](docs/tasks/).

## Layers

Dependencies point down only. A repo check reads `cargo metadata` and fails the build otherwise.

1. **Contracts:** `ez-protocol`. Depends on serde and schemars only.
2. **Engine:** `ez-models`, `ez-core`, `ez-tools`, `ez-sandbox`.
3. **Features:** `ez-crew`, `ez-memory`, `ez-skills`, `ez-ext`, `ez-motion`, `ez-lsp`, `ez-index`, `ez-bench`.
4. **Surfaces:** `ez`, `ez-tui`, `ez-client`, `ez-server`, `ez-browser`, `ez-desktop`, `ez-phone`, `site`.

A crate may use another crate of its own layer only through that crate's public API. Keep modules private (`pub(crate)`) unless another crate needs them.

## How to work

1. Take one task card from `docs/tasks/` with `status: ready` whose `depends_on` cards are merged.
2. Branch from `main`, named `type/issue-slug`: `fix/252-dialog-border`.
3. Read the card, the files it lists, and the crate's `AGENTS.md`.
4. Change only the files the card lists. Write the tests with the code.
5. Run `cargo xtask check` until it is clean.
6. Open one PR for the card. Fill in every heading of the template and link the card.

Stop and ask in the PR or issue, instead of guessing, when:
- the card is ambiguous or contradicts the code;
- the change needs a file the card does not list;
- a dependency must be added;
- a test cannot pass without changing behaviour somewhere else;
- a screen design and the card disagree.

Never:
- edit CI, lint config, `scripts/`, this file or `Cargo.lock` unless the card says so;
- skip hooks, use `--no-verify`, or mark tests `#[ignore]`;
- commit plans, notes, scratch files, logs or generated output that is not checked in on purpose;
- force-push `main`.

## Words

The people-like parts of ezCODE are **the crew**. On screen, in docs and in messages, a crew member is named by role ("builder is editing"); never "agent" or "bot". The words: crew, crew member, role, lead, helper, mission, crew channel, vault, taste, model set, schedule, rewind, compact. Skills, MCP, hooks and plugins keep their usual names.

## Code

- Rust stable, the version pinned in `rust-toolchain.toml`, edition 2024.
- `#![forbid(unsafe_code)]` in every crate except `ez-sandbox`, `ez-desktop` and `ez-phone`, where each `unsafe` block has a `// SAFETY:` comment.
- No `unwrap`, `expect` or `panic!` outside tests, except on an invariant the code has just checked, with a comment saying why it holds.
- Errors are enums (`thiserror`) in library crates and carry what the user needs to act. `anyhow` only in the `ez` binary.
- Validate data at trust boundaries only (files, network, model output, user input) with the types in `ez-protocol`. Inside the boundary, trust the types.
- States and results are enums. Match them exhaustively; no `_ =>` arm on an enum we own.
- No single-use helpers; inline them. No boolean flag parameters; write two functions or take an options struct.
- Prefer early returns over nesting.
- One concept per module, named after it in snake_case: `read_file.rs` holds `read_file`.
- Files at most 400 lines, functions at most 60. Split by concept when you get close, not by line count.
- Async on tokio. Never block the runtime: file and process work goes through tokio's APIs or `spawn_blocking`.
- Never log secrets. API keys and tokens go through `ez-core`'s secret store only.

## Screens

The terminal screens are designed first, cell by cell, in the Void, Paper and 16-colour looks at 160, 120 and 80 columns. A card that builds a screen links its design. Port it exactly: the same characters, colours, spacing, keys and timing. Do not tidy, improve or fill gaps; if the design lacks a state the card needs, ask. A PR that changes a screen shows the design and the build side by side.

## Ported code

Code ported from another project (pi, a crate, anywhere) names its source path, commit and license at the top of the file, and the license notice goes in `docs/third-party.md` in the same PR. Never copy code whose license is not MIT, Apache-2.0, BSD or ISC without asking.

## Comments and docs

- Default to no comment. Good names come first.
- A comment says *why*, never *what*. If the code needs a *what*, rename things.
- A comment is for a reader, never a plan, personal note, prompt, or session narration. No internal notes, handoffs, request IDs, or "let me" text in comments.
- Every public item gets a one-line doc comment (`///`).
- No `TODO` or `FIXME` without an issue number: `// TODO(#123): handle Windows paths`.
- No commented-out code. Delete it; git remembers.
- No emojis in code, comments, commit messages or docs. No "generated by AI" notes, no model names.
- A new command, flag or config key ships in the same PR as its docs.
- When behaviour changes, rewrite the doc that describes it. Docs describe the present; history lives in git and the changelog.

## Public text

This repository, its commit messages, PR titles and bodies, issues and comments are read by people who were not in your session. Everything here is finished text written for them.

- Say what changed and why. Do not narrate the work, apologise, or paste model reasoning.
- The person who opens a PR is its author. No `Co-Authored-By` lines or "generated with" footers for tools, no commits authored as a tool, no links to agent sessions, chats or artifacts.
- Notes, plans, handoffs, prompts, transcripts and design exports stay on your machine. So do agent and editor settings (`.claude/`, `.opencode/`, `.cursor/` and the rest); `.gitignore` lists them.
- No local paths such as `/Users/<name>/`, no tool or artifact metadata tags in HTML, and no secrets.
- No API keys, access tokens, passwords, private keys or hard-coded credentials, even in tests or comments. Never add a personal email address, private or workspace name, or an internal note.

PRs are squash-merged: the PR title becomes the commit subject on `main` and must be a conventional commit (`fix(tui): keep prompt focus after resize`); the body becomes its message. `scripts/check-repo.mjs` checks every tracked file and comment, the `commit-msg` hook runs `scripts/check-public-text.mjs` on local commits, and the `public-text` workflow checks PR text and commits, with the rules in `scripts/public-text-rules.mjs`.

## Tests

- `cargo test`. Unit tests in a `#[cfg(test)] mod tests` at the bottom of the file they test; cross-crate tests in the crate's `tests/`.
- Test behaviour through the public API, not private details.
- No real model or network calls. Use the fake provider in `ez-models` (`ez_models::fake`).
- No sleeps. Await the effect, or use tokio's paused time.
- A bug fix includes the test that failed before the fix.
- UI: render the screen into ratatui's `TestBackend` and compare the frame, as text, with a checked-in snapshot.

## Dependencies

- Ask before adding one. Say what it does that a hundred lines of our code cannot.
- Exact versions only (`serde = "=1.0.228"`), declared once in the workspace `Cargo.toml` and used with `workspace = true`.
- `cargo deny` checks licenses and advisories. `Cargo.lock` changes are reviewed like code.

## Git and PRs

- Conventional commits with one scope, the crate name without `ez-`: `feat(tools): add search tool`, `fix(tui): keep prompt focus after resize`, `docs(core): explain permission modes`. Use `repo` for the root and `site` for the landing page. Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.
- `main` is the only long-lived branch and always works. Every change reaches it through a squash-merged PR. A release is a tag on `main`, not a branch.
- One card or issue, one branch, one PR, one logical change. Delete what you replace in the same PR.
- Branch from the current `main`, not from another branch. Split large work into PRs that each land on `main` on their own.
- Delete the branch, and its worktree, as soon as its PR is merged or closed.
- Stage explicit paths: `git add crates/ez-tools/src/search.rs`. Never `git add -A` or `git add .`.
- Add a line to `CHANGELOG.md` under "Unreleased" for every user-visible change.
- A PR with any visible change includes a capture: terminal output as text, UI as a screenshot or GIF.

## Checks

`cargo xtask check` runs every gate CI runs; `cargo xtask setup` installs the tools it needs. lefthook runs the fast ones before each commit.

| Gate | Tool | Catches |
|---|---|---|
| Format | `cargo fmt --check` | Style drift |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` | Suspicious patterns, `unwrap` and the workspace lint list |
| Tests | `cargo test --workspace --all-features` | Behaviour regressions |
| Dependencies | `cargo deny check` | Licenses, advisories, duplicates |
| Unused dependencies | `cargo machete` | Dependencies nothing uses |
| Boundaries | `cargo xtask layers` | Dependencies between crates that point upward or are not in the table of `crates/xtask/src/layers.rs` |
| Repo rules | `node scripts/check-repo.mjs` | Stray files and folders, agent settings, design exports, session links, artifact metadata, local paths, secrets and API keys, internal notes, bare TODOs, commented-out code, comments that narrate a session, emojis and AI notes, oversized files, missing crate `AGENTS.md`; every text file and binary metadata |
| Public text | `public-text` workflow | PR titles that are not conventional commits, empty PR template headings, tool credits, session links, narration, secrets and API keys, internal notes and local paths in PR text and commit messages |
| Commits | `cargo xtask commit-msg` | Messages that break the convention |
| Speed | `ez-bench` | First frame, key to screen, idle CPU and memory past their targets |

A red check is never fixed by weakening the check. Fix the code, or ask.

## Repository layout

```
.cargo/       Cargo configuration
.github/      CI, issue and PR templates, CODEOWNERS
assets/       logo, icon and README images
crates/       the Cargo workspace, one crate per job, and xtask
demos/        VHS tapes and the GIFs recorded from them
docs/         architecture, roadmap, task cards
scripts/      repo checks and release tooling
site/         the landing page, deployed to Cloudflare Pages
vendor/       patched upstream crates, only with PATCHES.md
```

Nothing else goes at the top level. `scripts/check-repo.mjs` enforces this list.

## Issues and labels

- File non-security bugs, documentation gaps, and self-contained improvements as GitHub issues before opening fix pull requests, so contributors can discover and claim them.
- Keep security vulnerabilities and secret-handling flaws private per `SECURITY.md` rather than opening a public issue.
- Use standard GitHub and contributor labels: `bug`, `enhancement`, `documentation`, `accessibility`, `good first issue`, `help wanted`, `up-for-grabs`, `first-timers-only`, `easy`, `beginner`, `hacktoberfest`, and `rust`.
- Include the affected file paths, concrete acceptance criteria, and the test command in every contributor-facing issue.
