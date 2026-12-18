---
id: EZ-006
title: Define the first protocol events
milestone: M0
package: protocol
status: ready
size: M
depends_on: [EZ-001, EZ-002, EZ-007]
---

## Goal

The event types every surface renders, as Zod schemas with inferred TypeScript types, so `core`, `cli`, `tui` and later `server` agree on one contract.

## Files

- `packages/protocol/src/event.ts`: create. A discriminated union on `type`:
  - `session.started`: `sessionId`, `cwd`, `model` (`{ provider, id }`), `at` (ISO string).
  - `message.user`: `sessionId`, `messageId`, `text`.
  - `message.delta`: `sessionId`, `messageId`, `text` (a streamed chunk).
  - `message.done`: `sessionId`, `messageId`, `usage` (`{ inputTokens, outputTokens }`).
  - `thinking.state`: `sessionId`, `state` (`"idle" | "thinking" | "tool" | "waiting"`).
  - `tool.call`: `sessionId`, `callId`, `name`, `input` (`unknown`).
  - `tool.result`: `sessionId`, `callId`, `result` (`{ type: "ok", output: string } | { type: "error", message: string }`).
  - `session.error`: `sessionId`, `message`, `retryable` (boolean).
- `packages/protocol/src/event.test.ts`: create.
- `packages/protocol/src/index.ts`: change. Export `Event`, `eventSchema` and `parseEvent`.

## Behaviour

- `parseEvent(value: unknown)` returns `{ type: "ok", value: Event }` or `{ type: "error", error: string }`, where the error names the failing path. It never throws.
- Every schema is strict: unknown keys are errors.
- Each exported schema and type has a one-line doc comment.

## Acceptance

- [ ] `npm run check` passes.
- [ ] `npm test -w @ezcode/protocol` covers one valid and one invalid value for each event type, and an unknown `type`.
- [ ] A `switch` on `event.type` with no `default` type-checks only when it handles all eight types.

## Out of scope

- Config and server wire schemas; later cards add them.
- Any runtime other than Zod.
