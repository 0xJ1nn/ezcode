---
id: EZ-018
title: Add git hooks and the commit message check
milestone: M0
crate: repo
status: ready
size: S
depends_on: [EZ-015]
---

## Goal

Mistakes are caught on the contributor's machine at commit time, and commit messages follow the convention in `AGENTS.md`.

## Files

- `lefthook.yml`: create. `pre-commit`: `cargo fmt --all --check` and `node scripts/check-repo.mjs`. `commit-msg`: `cargo xtask commit-msg {1}`.
- `crates/xtask/src/commit_msg.rs`: create. The check.
- `crates/xtask/src/main.rs`: change. Add the `commit-msg` subcommand; `setup` runs `lefthook install` when lefthook is present and says how to get it when not.
- `scripts/check-repo.mjs`: change. Allow `lefthook.yml` at the root.

## Behaviour

- The first line must be `type(scope): summary` with a type from `AGENTS.md`, a scope that is a crate name without `ez-`, `repo` or `site`, a lower-case summary, no full stop, at most 72 characters.
- Merge and revert commits made by git pass.
- A failure prints the rule and a correct example.

## Dependencies

- None.

## Acceptance

- [ ] Tests cover a good message, each kind of bad first line, and a merge commit.
- [ ] `git commit -m "fixed stuff"` is refused once hooks are installed.

## Out of scope

- Checking the commit body.
