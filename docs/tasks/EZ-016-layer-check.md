---
id: EZ-016
title: Check crate layers with cargo xtask layers
milestone: M0
crate: repo
status: ready
size: S
depends_on: [EZ-015]
---

## Goal

A crate that depends on a crate in a higher layer fails the build, so the layers in `AGENTS.md` hold without a reviewer having to spot it.

## Files

- `crates/xtask/src/layers.rs`: create. The layer of every crate named in `AGENTS.md` "Layers", as a table, and the check.
- `crates/xtask/src/main.rs`: change. Add the `layers` subcommand and run it from `check`, after clippy.

## Behaviour

- Reads `cargo metadata --format-version 1 --no-deps` (run as a process; the output is parsed with a small reader in `layers.rs`, no JSON crate).
- For every workspace crate except `xtask`, every dependency that is a workspace crate must have a layer number lower than or equal to its own.
- A workspace crate missing from the table fails with a message naming it and the file to add it to.
- Output on failure: one line per bad edge, `ez-tools (2) depends on ez-crew (3)`.

## Dependencies

- None.

## Acceptance

- [ ] `cargo xtask layers` passes on the workspace.
- [ ] Tests cover an upward edge, a same-layer edge, a downward edge and an unknown crate.

## Out of scope

- Checking which modules a crate exposes; visibility is the compiler's job.
