---
id: EZ-004
title: Add git hooks and commit message lint
milestone: M0
package: root
status: ready
size: S
depends_on: [EZ-001]
---

## Goal

Contributors and agents see a broken rule before they push: `npm run check` runs on commit, and commit messages follow the convention in `AGENTS.md`.

## Files

- `lefthook.yml`: create. `pre-commit` runs `npm run check`. `commit-msg` runs `npx --no -- commitlint --edit {1}`.
- `commitlint.config.js`: create. Extends `@commitlint/config-conventional`. `scope-enum` lists every package name plus `root`, `ci`, `docs`, `site`, `deps`; `scope-empty` is an error; `subject-case` is lower case; `header-max-length` 72.
- `package.json`: change. Exact dev dependencies `lefthook`, `@commitlint/cli`, `@commitlint/config-conventional`. Script `prepare`: `lefthook install`.
- `.github/workflows/ci.yml`: change. Add a job for pull requests that runs commitlint over the PR's commits (`--from` the base SHA `--to` the head SHA).
- `package-lock.json`: change, by npm.

## Behaviour

- `git commit -m "fixed stuff"` is rejected locally with commitlint's message.
- `git commit -m "fix(core): keep session id on resume"` is accepted.

## Acceptance

- [ ] Both commands above behave as described in a fresh clone after `npm ci && npm run prepare`.
- [ ] CI fails on a PR with a commit message that has no scope.

## Out of scope

- Pre-push hooks and running the test suite on commit.
