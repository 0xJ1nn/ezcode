---
id: EZ-020
title: Add the M1 crate skeletons and ez --version
milestone: M0
crate: repo
status: ready
size: M
depends_on: [EZ-015, EZ-016]
---

## Goal

Every crate v0.1 needs exists, empty but in its layer with its rules, and the `ez` binary builds and prints its version, so M1 cards can start in parallel.

## Files

- For each of `ez-models`, `ez-core`, `ez-tools`, `ez-motion`, `ez-tui`: `crates/<crate>/Cargo.toml`, `crates/<crate>/src/lib.rs` (a crate doc comment, nothing else), `crates/<crate>/AGENTS.md` (the crate's job from `docs/architecture.md`, what belongs in it and what does not, its layer).
- `crates/ez/Cargo.toml`, `crates/ez/src/main.rs`, `crates/ez/AGENTS.md`: create. The binary is named `ez`.
- `crates/xtask/src/layers.rs`: change only if a crate is missing from the table.

## Behaviour

- `ez --version` prints `ez <version>` from `Cargo.toml` and exits 0. Any other argument prints a one-line "not built yet" message to stderr and exits 2.
- Each crate depends on nothing yet except what its `lib.rs` needs to compile.

## Dependencies

- None.

## Acceptance

- [ ] `cargo xtask check` passes, including the layer check.
- [ ] `cargo run -p ez -- --version` prints the version.
- [ ] `node scripts/check-repo.mjs` finds an `AGENTS.md` in every crate.

## Out of scope

- Argument parsing beyond `--version`; the CLI card adds it.
