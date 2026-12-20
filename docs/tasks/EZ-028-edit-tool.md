---
id: EZ-028
title: Add the edit tool
milestone: M1
crate: ez-tools
status: done
size: M
depends_on: [EZ-027]
---

## Goal

A crew member can change parts of a text file by exact replacement, for few tokens, and sees the change as a diff.

## Files

- `crates/ez-tools/src/edit.rs`: create. `EditTool`.
- `crates/ez-tools/src/lib.rs`: change. Export `EditTool`.
- `crates/ez-tools/tests/tools/edit.rs`: create. `tests/tools/main.rs`: change. Declare it.
- `Cargo.toml`, `crates/ez-tools/Cargo.toml`: change. Add `similar`.

## Behaviour

- Input: `{ path, edits: [{ old, new }] }`. Unknown arguments are refused.
- Every `old` must appear exactly once in the file as it was before the call, overlapping matches counted. All edits are matched against that original, then applied together, so their order does not matter.
- Output: the hunks of a unified diff with three lines of context, without a file header.
- Line endings are kept. In a file that uses CRLF, line feeds in `old` and `new` match and become CRLF, because the read tool shows no carriage returns. In a file with mixed endings a match in either form counts, and the replacement takes the form it matched.
- A byte order mark, and a missing final line feed, are kept.
- Nothing is written unless every edit can be applied.
- Errors as results, naming the edit by its position from 1: no edits; an empty `old`; `old` equal to `new`; `old` not found, saying to read the file again and copy the text without line numbers; `old` found more than once, with the line numbers of up to five matches; two edits that overlap.
- A file that is not UTF-8 is refused, because writing it back would damage it. The path, size and binary rules are those of `project::read_text`.
- A cancelled call writes nothing.
- Matching and diffing run in `spawn_blocking`.

## Dependencies

- `similar` `=3.3.0` (Apache-2.0), with only the features the diff needs. A correct, fast line diff is well over a hundred lines of code.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] Tests cover every behaviour and error above, and each error test checks that the file is unchanged.

## Out of scope

- Fuzzy matching, and patches in diff format.
- Creating files; the write tool does that.
- Stopping two calls from editing one file at once; `ez-core` orders calls.
