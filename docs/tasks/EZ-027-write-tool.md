---
id: EZ-027
title: Add the write tool
milestone: M1
crate: ez-tools
status: done
size: M
depends_on: [EZ-023]
---

## Goal

A crew member can create a text file or replace a whole one, and every file tool shares one guard that keeps paths inside the project.

## Files

- `crates/ez-tools/src/project.rs`: create. Resolving existing and new paths inside the project, and opening a text file. The checks move here from `read.rs`.
- `crates/ez-tools/src/write.rs`: create. `WriteTool`.
- `crates/ez-tools/src/read.rs`, `src/tool.rs`, `src/lib.rs`: change. Use the shared guard; export `WriteTool`.
- `crates/ez-tools/tests/tools/`: create. One test binary with a module per tool; `tests/read.rs` moves into it.

## Behaviour

- Input: `{ path, content }`. Output: `created` or `replaced`, the path and the number of lines.
- Missing directories are created.
- Errors as results: a path that leaves the project through `..`, an absolute path or a link; a link whose target does not exist; a directory; a file used as a directory.
- A cancelled call writes nothing and creates no directory.
- The read tool behaves as before.

## Dependencies

- None.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] Tests cover every behaviour and error above, and show that nothing was written outside the project.

## Out of scope

- Changing part of a file; the edit tool does that.
- Permission prompts and checkpoints; `ez-core` adds them.
