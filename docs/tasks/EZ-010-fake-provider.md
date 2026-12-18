---
id: EZ-010
title: Add a scripted fake model provider for tests
milestone: M1
package: models
status: ready
size: S
depends_on: [EZ-006, EZ-007]
---

## Goal

Every package can test model-driven behaviour with no network and no keys, by scripting what a model "says".

## Files

- `packages/models/test/fake-provider.ts`: create. `createFakeProvider(script: FakeTurn[])`, where a `FakeTurn` is `{ type: "text", chunks: string[] } | { type: "tool", name: string, input: unknown } | { type: "error", message: string, retryable: boolean }`.
- `packages/models/test/fake-provider.test.ts`: create.
- `packages/models/package.json`: change. Add an `exports` entry `./test` for `test/fake-provider.ts` so other packages' tests import `@ezcode/models/test`.

## Behaviour

- Each call to `stream()` consumes the next `FakeTurn` and yields the same `protocol` events the real adapter yields (EZ-011): `message.delta` per chunk then `message.done`, or a `tool.call`, or a `session.error`.
- Usage is counted as one token per chunk, so tests can assert on it.
- Calling `stream()` after the script is exhausted yields `session.error` with `"fake provider script exhausted"`.
- `calls` exposes every request it received, for assertions.

## Acceptance

- [ ] `npm test -w @ezcode/models` covers text, tool, error and exhaustion.
- [ ] knip does not flag the `./test` entry.

## Out of scope

- Simulated latency or random failures.
