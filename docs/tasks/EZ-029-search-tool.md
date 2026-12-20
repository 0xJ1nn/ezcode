---
id: EZ-029
title: Add the search tool
milestone: M1
crate: ez-tools
status: done
size: M
depends_on: [EZ-027]
---

## Goal

A crew member can find text and files in the project at ripgrep speed, without seeing ignored files and without flooding the model's context.

## Files

- `crates/ez-tools/src/search.rs`: create. `SearchTool`.
- `crates/ez-tools/src/lib.rs`: change. Export `SearchTool`.
- `crates/ez-tools/tests/tools/search.rs`: create. `tests/tools/main.rs`: change. Declare it.
- `Cargo.toml`, `crates/ez-tools/Cargo.toml`: change. Add the crates below.

## Behaviour

- Input: `{ pattern?, path?, glob? }`. At least one of `pattern` and `glob` is needed. `pattern` is a regular expression, matched line by line and case-sensitively. `path` is a file or directory of the project, the project by default. `glob` filters files by their path from the project directory; one that starts with `!` leaves files out.
- With a pattern, the output lists each file's path from the project directory on its own line, then its matching lines as `<line number>: <text>`.
- Without a pattern, the output lists the paths of the files the glob selects.
- Files are in path order, so the same search gives the same output.
- `.gitignore` and `.ignore` files are honoured, also outside a git repository and whatever the glob selects. Hidden files are searched; `.git` is not. Links are not followed. Binary files are skipped.
- At most 200 matching lines, or 500 paths, are returned, the first in path order. A last line says how many matches or files were left out and to narrow the search.
- A line longer than 300 characters is cut, ending with `…`.
- Files and directories that cannot be read are counted in a last line instead of failing the search.
- Nothing found is the text `no matches`.
- Errors as results: a pattern or a glob that does not parse, with the parser's message; a `path` outside the project or missing.
- The walk is parallel and runs in `spawn_blocking`. It stops soon after the call is cancelled, which is then an error. Memory stays bounded however many lines match: while walking, keep only what can still be among the first results in path order, and count the rest.

## Dependencies

- `ignore` `=0.4.35`, `grep-searcher` `=0.1.18`, `grep-regex` `=0.1.15`, and `grep-matcher` `=0.1.10` only if it is used directly (all MIT or Unlicense). They are the parts of ripgrep: gitignore rules, parallel walking and fast line search.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] Tests cover every behaviour and error above, including both limits and running the same search twice with the same result.

## Out of scope

- Matches across lines, context lines and replacing.
- An index; a later card adds one.
