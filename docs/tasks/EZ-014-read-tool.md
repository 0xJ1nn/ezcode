---
id: EZ-014
title: Add the read tool
milestone: M1
package: tools
status: ready
size: S
depends_on: [EZ-006, EZ-007]
---

## Goal

The agent can read a text file from the project, in a form that is cheap in tokens and safe for large or binary files.

## Files

- `packages/tools/src/read.ts`: create. Exports `readTool`: `{ name: "read", description, input: zod schema, run(input, ctx) }`.
- `packages/tools/src/read.test.ts`: create. Uses a temporary directory per test.
- `packages/tools/src/tool.ts`: create. The `Tool` type shared by all tools: `name`, `description`, `input` (a Zod schema), and `run(input, ctx): Promise<ToolResult>`, where `ToolResult` is the `tool.result` result union from `protocol` and `ctx` is `{ cwd: string; signal: AbortSignal }`.
- `packages/tools/src/index.ts`: change. Export `Tool`, `ToolResult` and `readTool`.

## Behaviour

- Input: `{ path: string, offset?: number, limit?: number }`. `offset` is the first line (1-based, default 1); `limit` defaults to 2000 lines.
- Output: the lines, each prefixed with its line number and a tab, then a final line saying how many lines remain if any were cut.
- Lines longer than 2000 characters are cut, ending with `…`.
- Errors as results, never throws: path outside `ctx.cwd` (after resolving symlinks), not found, a directory, a binary file (a NUL byte in the first 8 KB), or larger than 10 MB.

## Acceptance

- [ ] `npm test -w @ezcode/tools` covers every behaviour and error above.
- [ ] `../` and symlink escapes from `cwd` are rejected in tests.

## Out of scope

- Images and PDFs; a later card adds them.
- Permission prompts; `core` asks before running tools.
