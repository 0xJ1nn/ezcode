---
id: EZ-015
title: Set up the Cargo workspace and cargo xtask
milestone: M0
crate: repo
status: ready
size: M
depends_on: []
---

## Goal

The repo builds as one Cargo workspace, and `cargo xtask check` runs the gates that exist so far, so every later card has a place to land and one command to prove it.

## Files

- `Cargo.toml`: create. `[workspace]` with `members = ["crates/*"]`, `resolver = "3"`, `[workspace.package]` (edition 2024, license MIT, repository), and `[workspace.lints]` with `rust.unsafe_code = "forbid"`, `clippy.unwrap_used = "deny"`, `clippy.expect_used = "deny"`, `clippy.panic = "deny"`, `clippy.todo = "deny"`, `clippy.dbg_macro = "deny"`.
- `rust-toolchain.toml`: create. The current stable Rust, with `rustfmt` and `clippy`.
- `rustfmt.toml`: create. `max_width = 120`, nothing else.
- `.cargo/config.toml`: create. `[alias] xtask = "run --quiet --package xtask --"`.
- `crates/xtask/Cargo.toml`, `crates/xtask/src/main.rs`, `crates/xtask/AGENTS.md`: create. Subcommands `check` and `setup`.
- `scripts/check-repo.mjs`: change. Allow the top-level `crates/` and `.cargo/`, plus the root files `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` and `rustfmt.toml`; drop `packages/` and `apps/`; require `AGENTS.md` and `Cargo.toml` in each `crates/*`; treat `.rs` and `.toml` as code and text.
- `.gitignore`: change. Ignore `/target`.

## Behaviour

- `cargo xtask check` runs, in order and stopping at the first failure: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `node scripts/check-repo.mjs`. Each step prints its name first. Later cards add steps.
- `cargo xtask setup` adds `rustfmt` and `clippy` through rustup and says which other tools later gates need. It installs nothing else.
- `xtask` uses only the standard library.

## Dependencies

- None.

## Acceptance

- [ ] `cargo xtask check` passes on a fresh clone.
- [ ] Adding `let x: Option<u8> = None; x.unwrap();` to any crate makes `cargo xtask check` fail at clippy.
- [ ] A file in a new top-level folder makes `node scripts/check-repo.mjs` fail.

## Out of scope

- Any product crate; EZ-019 and EZ-020 add them.
- CI; EZ-017 moves it to these commands.
