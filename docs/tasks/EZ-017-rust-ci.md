---
id: EZ-017
title: Run the Rust gates in CI
milestone: M0
crate: repo
status: ready
size: M
depends_on: [EZ-015, EZ-016]
---

## Goal

Every pull request runs the same gates as `cargo xtask check`, on Linux and macOS, so a contributor sees what is wrong before a reviewer does.

## Files

- `.github/workflows/ci.yml`: change. Replace the npm steps with: checkout, the toolchain from `rust-toolchain.toml`, a cache of `~/.cargo` and `target/` keyed on `Cargo.lock`, then `cargo xtask check`. A matrix of `ubuntu-latest` and `macos-latest`.
- `deny.toml`: create. Allow MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0 and Zlib; deny advisories and yanked crates; warn on duplicate versions.
- `crates/xtask/src/main.rs`: change. Add `cargo deny check` and `cargo machete` to `check`; `setup` installs both with `cargo install --locked`.
- `.github/dependabot.yml`: change. Replace npm with cargo, weekly, grouped.
- `scripts/check-repo.mjs`: change. Allow `deny.toml` at the root.
- `.github/pull_request_template.md`: change. The checklist says `cargo xtask check` instead of `npm run check`.

## Behaviour

- CI fails when any step of `cargo xtask check` fails, and its log names the step.
- Third-party actions are pinned to a full commit SHA.

## Dependencies

- `cargo-deny` and `cargo-machete` as installed tools, not crate dependencies.

## Acceptance

- [ ] A PR that breaks formatting fails CI on both systems.
- [ ] `cargo xtask check` passes locally with the new steps.

## Out of scope

- Windows in CI; it arrives with v1.0.
- Release builds; the release script is its own card.
