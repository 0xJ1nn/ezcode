---
id: EZ-033
title: Use one home folder helper for Windows
milestone: M1
crate: ez-models
status: done
size: M
depends_on: [EZ-031]
---

## Goal

`ez` finds the user's home folder on Windows as well as macOS and Linux, and every config, session, cache and instruction path uses the same helper.

## Files

- `crates/ez-models/src/home.rs`: create. `home`, `config_dir`, `cache_dir` and `state_dir`, with `HOME`, `USERPROFILE`, `HOMEDRIVE` and `HOMEPATH` fallbacks and XDG overrides.
- `crates/ez-models/src/lib.rs`: change. Export the module.
- `crates/ez-models/src/catalog_refresh.rs`: change. Use the shared cache folder.
- `crates/ez-core/src/config.rs`, `crates/ez-core/src/session_log.rs`, `crates/ez-core/src/agents_md.rs`: change. Use the shared folders.
- `crates/ez/src/tui_session.rs`, `crates/ez/src/tools_adapter.rs`, `crates/ez/src/import.rs`: change. Use the shared home folder.
- `crates/ez-tui/src/kit/text.rs`: change. Write the shared home as `~` with either separator.
- `docs/tasks/README.md`: change. Add this card to the index.

## Behaviour

- `HOME` wins when it is set and non-empty, so existing callers and tests can isolate a home folder.
- Without `HOME`, `USERPROFILE` is the home folder; without either, `HOMEDRIVE` and `HOMEPATH` are joined.
- `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` override the matching folder under home when set and non-empty.
- Config, sessions, catalog cache, skills and instruction files all use the same folders.

## Dependencies

None.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] `cargo test -p ez-models home` passes with tests for the fallbacks and XDG overrides.
- [ ] `cargo test -p ez-core` passes on Windows and Unix.

## Out of scope

- Moving existing files from one folder layout to another.
- Changing the home folder used by the sandbox on macOS.
