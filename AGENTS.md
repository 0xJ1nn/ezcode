# AGENTS.md

Rules for anyone changing this repository: people and coding agents alike, whatever the model or harness. Read this file first, then the `AGENTS.md` of the package you are working in. Nothing else is required reading.

ezCODE is an open-source agentic coding ecosystem: any model, any agent, any device. It is built on the [pi](https://github.com/earendil-works/pi) engine packages and ships as the `ez` CLI first, then a desktop app, then mobile.

## Where to look

| You are changing | Read | Lives in |
|---|---|---|
| Event, message, config or wire types | `packages/protocol/AGENTS.md` | `packages/protocol/` |
| Model login, catalog, streaming | `packages/models/AGENTS.md` | `packages/models/` |
| Sessions, the turn loop, permissions, config | `packages/core/AGENTS.md` | `packages/core/` |
| A tool the agent can call | `packages/tools/AGENTS.md` | `packages/tools/` |
| Profiles, crews, handoff, approvals | `packages/agents/AGENTS.md` | `packages/agents/` |
| The Markdown vault and recall | `packages/memory/AGENTS.md` | `packages/memory/` |
| SKILL.md loading | `packages/skills/AGENTS.md` | `packages/skills/` |
| Extensions, themes, loader packs, MCP | `packages/extensions/AGENTS.md` | `packages/extensions/` |
| Loading and thinking animations | `packages/motion/AGENTS.md` | `packages/motion/` |
| The terminal UI | `packages/tui/AGENTS.md` | `packages/tui/` |
| The `ez` command, flags, print and JSON modes | `packages/cli/AGENTS.md` | `packages/cli/` |
| The local HTTP and WebSocket API | `packages/server/AGENTS.md` | `packages/server/` |
| The desktop app | `apps/desktop/AGENTS.md` | `apps/desktop/` |
| The landing page | this file | `site/` |
| CI, templates, repo checks | ask a maintainer first | `.github/`, `scripts/` |

The architecture and why it is shaped this way: [`docs/architecture.md`](docs/architecture.md). Work to do: [`docs/tasks/`](docs/tasks/).

## Layers

Imports point down only. dependency-cruiser fails the build otherwise.

1. **Contracts:** `protocol`. Depends on nothing but Zod.
2. **Engine:** `models`, `core`, `tools`.
3. **Features:** `agents`, `memory`, `skills`, `extensions`, `motion`.
4. **Surfaces:** `cli`, `tui`, `server`, `apps/desktop`, `site`.

A package may import its own layer only through that package's public `index.ts`. No package imports another's internals.

**pi adapter rule:** each pi package is imported in exactly one ezCODE package: `pi-ai` in `models`, `pi-agent-core` in `core`, `pi-tui` in `tui`. Nowhere else. Pi versions are pinned exactly and upgraded one per PR, with pi's changelog linked. If upstream blocks a feature, vendor that one package into `vendor/` with a `PATCHES.md`; never patch silently.

## How to work

1. Take one task card from `docs/tasks/` with `status: ready` whose `depends_on` cards are merged.
2. Branch from `main`, named after the card: `ez-014-read-tool`.
3. Read the card, the files it lists, and the package `AGENTS.md`.
4. Change only the files the card lists. Write the tests with the code.
5. Run `npm run check` and the package tests until both are clean.
6. Open one PR for the card. Fill in every heading of the template and link the card.

Stop and ask in the PR or issue, instead of guessing, when:
- the card is ambiguous or contradicts the code;
- the change needs a file the card does not list;
- a dependency must be added;
- a test cannot pass without changing behaviour somewhere else.

Never:
- edit CI, lint config, `scripts/`, this file or lockfiles unless the card says so;
- skip hooks, use `--no-verify`, or mark tests skipped or `.only`;
- commit plans, notes, scratch files, logs or generated output that is not checked in on purpose;
- force-push `main`.

## Code

- TypeScript strict, ESM, Node 22.19 or newer.
- No `any`, no `as unknown as`, no non-null `!` on values you have not checked. Use `unknown` and narrow.
- Validate data at trust boundaries only (files, network, model output, user input) with the schemas in `protocol`. Inside the boundary, trust the types.
- States and results are tagged unions: `{ type: "ok", value } | { type: "error", error }`. Switch on `type` exhaustively.
- Top-level `import` only. No `require`, no dynamic `import()` except for loading user extensions.
- No single-use helpers; inline them. No boolean flag parameters; write two functions or take an options object.
- Prefer early returns over nesting. Avoid `try`/`catch` except at boundaries, where it turns a thrown error into a result.
- One concept per file, named after it in kebab-case: `read-file.ts` exports `readFile`.
- Files at most 400 lines, functions at most 60. Split by concept when you get close, not by line count.
- Async all the way. No sync file or process APIs outside scripts.
- Never log secrets. API keys and tokens go through `core`'s secret store only.

## Comments and docs

- Default to no comment. Good names come first.
- A comment says *why*, never *what*. If the code needs a *what*, rename things.
- Every exported function, type and constant gets a one-line doc comment.
- No `TODO` or `FIXME` without an issue number: `// TODO(#123): handle Windows paths`.
- No commented-out code. Delete it; git remembers.
- No emojis in code, comments, commit messages or docs. No "generated by AI" notes, no model names.
- A new command, flag or config key ships in the same PR as its docs.
- When behaviour changes, rewrite the doc that describes it. Docs describe the present; history lives in git and the changelog.

## Public text

This repository, its commit messages, PR titles and bodies, issues and comments are read by people who were not in your session. Everything here is finished text written for them.

- Say what changed and why. Do not narrate the work ("Let me...", "Now I will..."), apologise, or paste model reasoning.
- The person who opens a PR is its author. No `Co-Authored-By` lines or "generated with" footers for tools, no commits authored as a tool, no links to agent sessions, chats or artifacts.
- Notes, plans, handoffs, prompts, transcripts and design exports stay on your machine. So do agent and editor settings (`.claude/`, `.opencode/`, `.cursor/` and the rest); `.gitignore` lists them.
- No local paths such as `/Users/<name>/` and no secrets.

PRs are squash-merged: the PR title becomes the commit subject on `main` and must be a conventional commit (`fix(tui): keep prompt focus after resize`); the body becomes its message. `scripts/check-repo.mjs` checks files and the `public-text` workflow checks PR text and commits, with the rules in `scripts/public-text-rules.mjs`.

## Tests

- Vitest. One test file next to each source file: `read-file.ts` and `read-file.test.ts`.
- Test behaviour through the public function, not private details.
- No real model or network calls. Use the fake provider in `packages/models/test/fake-provider.ts`.
- No sleeps or timers. Await the effect, or use Vitest fake timers.
- A bug fix includes the test that failed before the fix.
- UI and terminal output: snapshot the rendered frame as text.

## Dependencies

- Ask before adding one. Say what it does that twenty lines of our code cannot.
- Exact versions only (`"zod": "4.1.5"`, never `^`). Install with `npm ci --ignore-scripts`.
- Lockfile changes are reviewed like code.

## Git and PRs

- Conventional commits with one scope, the package name: `feat(tools): add search tool`, `fix(tui): keep prompt focus after resize`, `docs(core): explain permission modes`. Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.
- One card, one PR, one logical change. Delete what you replace in the same PR.
- Stage explicit paths: `git add packages/tools/src/search.ts`. Never `git add -A` or `git add .`.
- Add a changeset (`npx changeset`) when a published package changes.
- A PR with any visible change includes a capture: terminal output as text, UI as a screenshot or GIF.

## Checks

`npm run check` runs every gate CI runs except the full test suite. lefthook runs it before each commit.

| Gate | Tool | Catches |
|---|---|---|
| Format and lint | `biome ci` | Style drift, unused code, suspicious patterns |
| Types | `tsc -b` | `any` leaks, broken contracts between packages |
| Tests | `vitest run` | Behaviour regressions |
| Dead code | `knip` | Unused files, exports and dependencies |
| Boundaries | `dependency-cruiser` | Upward imports, pi outside its adapter, cycles |
| Repo rules | `node scripts/check-repo.mjs` | Stray files and folders, agent settings, design exports, session links, local paths, bare TODOs, commented-out code, emojis and AI notes, oversized files, missing package `AGENTS.md` |
| Public text | `public-text` workflow | PR titles that are not conventional commits, empty PR template headings, tool credits, session links, narration and local paths in PR text and commit messages |
| Commits | `commitlint` | Messages that break the convention |

A red check is never fixed by weakening the check. Fix the code, or ask.

## Repository layout

```
.github/      CI, issue and PR templates, CODEOWNERS
apps/         desktop (phase 2)
assets/       logo, icon and README images
demos/        VHS tapes and the GIFs recorded from them
docs/         architecture, roadmap, task cards
packages/     the npm workspaces, one job each
scripts/      repo checks and release tooling
site/         the landing page, deployed to GitHub Pages
vendor/       patched upstream packages, only with PATCHES.md
```

Nothing else goes at the top level. `scripts/check-repo.mjs` enforces this list.
