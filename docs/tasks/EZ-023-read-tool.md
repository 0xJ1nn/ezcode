---
id: EZ-023
title: Add the read tool
milestone: M1
crate: ez-tools
status: ready
size: S
depends_on: [EZ-019, EZ-020]
---

## Goal

A crew member can read a text file from the project, in a form that is cheap in tokens and safe for large or binary files.

## Files

- `crates/ez-tools/src/tool.rs`: create. `pub trait Tool` with `name`, `description`, `input_schema` (JSON Schema from schemars) and `async fn run(&self, input: serde_json::Value, ctx: &Context) -> ToolResult`, where `ToolResult` is the `tool.result` result from `ez-protocol` and `Context` holds `cwd` and a cancellation token.
- `crates/ez-tools/src/read.rs`: create. `ReadTool`. Tests use a temporary directory each.
- `crates/ez-tools/src/lib.rs`: change. Export `Tool`, `Context` and `ReadTool`.

## Behaviour

- Input: `{ path, offset?, limit? }`. `offset` is the first line (1-based, default 1); `limit` defaults to 2000 lines.
- Output: the lines, each prefixed with its line number and a tab, then a final line saying how many lines remain if any were cut.
- Lines longer than 2000 characters are cut, ending with `…`.
- Errors as results, never panics: a path outside `cwd` after resolving symlinks, not found, a directory, a binary file (a NUL byte in the first 8 KB), or larger than 10 MB.

## Dependencies

- `tokio` (`fs`), `tokio-util` for the cancellation token, `schemars`, `serde_json`. Exact versions, approved in the PR.

## Acceptance

- [ ] Tests cover every behaviour and error above.
- [ ] `../` and symlink escapes from `cwd` are rejected in tests.

## Out of scope

- Images and PDFs; a later card adds them.
- Permission prompts; `ez-core` asks before running tools.
