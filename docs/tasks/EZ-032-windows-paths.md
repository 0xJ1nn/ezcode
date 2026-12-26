---
id: EZ-032
title: Normalize Windows paths in permission rules
milestone: M1
crate: ez-core
status: done
size: M
depends_on: [EZ-031]
---

## Goal

Permission rules enforce the same paths on Windows as on Unix, whether a separator is written as a slash or a backslash, a folder differs only in case, or a file is named through a Windows alias.

## Files

- `crates/ez-core/src/permissions.rs`: change. Compare path rules without case on Windows.
- `crates/ez-core/src/permissions/paths.rs`: create. Normalize separators and Windows file names in one place, and strip a matching project prefix without case on Windows.
- `crates/ez-core/tests/windows_paths.rs`: create. Add Windows tests for files that run later, deny and allow rules with either separator and case, and secret file spellings.
- `crates/ez-core/tests/sandbox_parity.rs`: change. Compare path patterns without case on Windows.
- `docs/tasks/README.md`: change. Add this card to the index.

## Behaviour

- A path rule treats `/` and `\` as the same separator.
- On Windows, path rules compare without case.
- A path under the project is relative to it even when the drive prefix or folder case differs.
- A secret or instruction file named with a trailing dot or space, or an alternate data stream suffix, is treated as the plain file name.
- A path component naming a file that runs later is recognized with either separator and Windows trailing-dot or space aliases.

## Dependencies

None.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] `cargo test -p ez-core --test dodges` passes on Windows and Unix.
- [ ] `cargo test -p ez-core --test permissions_safety` passes on Windows and Unix.

## Out of scope

- Shell command rules for Windows shells.
- Changing the sandbox on macOS or adding a sandbox on Windows.
