---
id: EZ-031
title: Build and handle keys on Windows
milestone: M1
crate: repo
status: done
size: M
depends_on: []
---

## Goal

The workspace compiles and runs its tests on Windows, and one key press counts once in the terminal UI on Windows.

## Files

- `.gitattributes`: create. Keep text files at LF line endings.
- `crates/ez-bench/src/contenders.rs`: change. Guard Unix metadata calls so the crate compiles on Windows.
- `crates/ez-bench/src/tools.rs`: change. Guard the Unix process-group call so the crate compiles on Windows.
- `crates/ez-bench/src/terminal.rs`: change. Guard the Unix terminal setup so the crate compiles on Windows.
- `crates/ez-tui/src/app/mod.rs`: change. Ignore key release events.
- `crates/ez-tui/src/app/wake.rs`: change. A release event does not need a fresh frame.
- `crates/ez-tools/src/sites.rs`: change. Keep the Unix site timing only on Unix.
- `crates/ez-core/src/secrets.rs`, `crates/ez-core/src/keychain_answers.rs`: change. Keep Unix keychain imports and constants only on Unix.
- `crates/ez/src/headless/signals.rs`, `crates/ez/src/host/mod.rs`, `crates/ez/src/main.rs`: change. Keep Unix-only signal and server state from warning on Windows, and let `ez server` report that no server runs there.
- `crates/ez/src/import.rs`: change. Show the import report with forward slashes on Windows.
- `crates/ez-tools/tests/tools/main.rs`, `crates/ez-tools/tests/tools/read.rs`, `crates/ez-core/tests/rewind_review.rs`, `crates/ez-core/tests/rewind_put_back.rs`, `crates/ez-core/tests/rewind_regressions.rs`, `crates/ez/tests/cli/network.rs`: change. Keep test setup warnings off on Windows.
- `crates/ez-core/tests/commands_rewind.rs`, `crates/ez-core/tests/side_by_side.rs`: change. Keep the tests that run `/bin/sh` to Unix.
- `docs/tasks/README.md`: change. Add this card to the index.

## Behaviour

- `.gitattributes` marks text files for LF endings and binary assets as binary.
- The TUI ignores `KeyEventKind::Release`, so a key reported as pressed and released is handled once.
- `ez-bench` compiles on Windows; its benchmark measurements remain Unix-only.
- `cargo check -p ez` has no server or signal warnings on Windows.

## Dependencies

None.

## Acceptance

- [ ] `cargo xtask check` passes on macOS and Linux.
- [ ] `cargo check -p ez`, `cargo test --workspace --exclude ez-bench` and `cargo clippy --workspace --exclude ez-bench --all-targets --all-features -- -D warnings` pass on Windows.
- [ ] A key release event does not insert text in a rendered TUI test.

## Out of scope

- The Windows shell tool, keychain storage, installers and the background server.
