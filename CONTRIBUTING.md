# Contributing to ezCODE

Thank you for helping. ezCODE is built by people and by coding agents working from the same rules, and the rules are short: [`AGENTS.md`](AGENTS.md). Read it before your first change.

## Before you start

- **Bugs:** open an issue with the bug template. Include `ez --version`, your OS and the smallest steps that reproduce it.
- **Features:** open an issue with the feature template first. A PR for a feature nobody agreed on may be closed, however good it is.
- **Work to pick up:** task cards in [`docs/tasks/`](docs/tasks/) with `status: ready`. Comment on the card's issue to claim it.
- **Security problems:** never in a public issue. See [`SECURITY.md`](SECURITY.md).

## Setup

You need Node 22.19 or newer and git.

```sh
git clone https://github.com/0xJ1nn/ezcode.git
cd ezcode
npm ci --ignore-scripts
npm run check
```

`npm run check` runs every gate CI runs except the full test suite. lefthook runs it before each commit.

## Making a change

1. Branch from `main`, named after the card: `ez-014-read-tool`.
2. Change only the files the card lists, and write tests with the code.
3. Run `npm run check` and `npm test` until both are clean.
4. Commit with a conventional message and one scope: `feat(tools): add search tool`.
5. Add a changeset with `npx changeset` if a published package changed.
6. Open a PR and fill in every heading of the template.

## Pull requests

- One card or issue per PR, one logical change.
- CI must be green. A red check is fixed in the code, never by weakening the check.
- PRs are squash-merged, so the PR title becomes the commit on `main`. Write it as a conventional commit: `feat(tools): add search tool`.
- Any visible change includes a capture: terminal output as text, UI as a screenshot or GIF.
- Maintainers review intent and design; the gates cover style. Expect one round of notes at most for a well-scoped card.

## Using coding agents

You are welcome to use any coding agent or model. You are responsible for every line you submit: read it, run it, and be ready to explain it. Point your agent at `AGENTS.md`; most agents read it automatically, and `CLAUDE.md` points there too.

What you submit is public text, so it follows [`AGENTS.md`](AGENTS.md), "Public text":

- Write the PR title and description yourself, for a reader. Say what changed and how you checked it. Do not paste the agent's summary or reasoning.
- You are the author. No `Co-Authored-By` lines or "generated with" footers for tools, and no links to agent sessions or chats.
- Keep your agent's settings, notes and plans out of the PR; `.gitignore` already ignores the common ones.

The `public-text` check enforces the mechanical part. A PR that is clearly generated without review (off-card changes, an empty or pasted description, an author who cannot answer questions about it) is labelled `slop` and closed. Reply on it if you think that was a mistake.

## Triage

Maintainers sort every issue and PR with labels:

| Label | Meaning |
|---|---|
| `needs-triage` | New; no maintainer has looked yet. Issue forms add it. |
| `needs-info` | Waiting for you. Without a reply in three weeks it closes; reply any time to reopen. |
| `good first issue` | Small, well-described, a good start. |
| `help wanted` | Agreed and open for anyone to take. |
| `first-contribution` | Your first PR here. Welcome; expect a little more guidance. |
| `pkg: <name>`, `site`, `repo`, `documentation` | What the PR touches. Added automatically. |
| `slop` | Closed: generated without review. |

## Code of conduct

Everyone in this project follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
