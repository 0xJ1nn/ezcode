---
id: EZ-011
title: Stream models through pi-ai
milestone: M1
package: models
status: ready
size: M
depends_on: [EZ-010]
---

## Goal

`@ezcode/models` is the only door to model providers: it lists models and streams a reply as `protocol` events, using `@earendil-works/pi-ai` underneath.

## Files

- `packages/models/package.json`: change. Exact dependency on `@earendil-works/pi-ai`. Read its changelog and link the version in the PR.
- `packages/models/src/catalog.ts`: create. `listModels()` returns `{ provider, id, name, contextWindow }[]` for providers that have credentials, from `builtinModels().getAvailable()`.
- `packages/models/src/stream-reply.ts`: create. `streamReply(request, options)` maps pi-ai's stream events to `protocol` events: text deltas to `message.delta`, the final message to `message.done` with usage, tool calls to `tool.call`, failures to `session.error` with `retryable` set for rate limits and network errors.
- `packages/models/src/stream-reply.test.ts`, `packages/models/src/catalog.test.ts`: create. Use a stub `Models` object; no network.
- `packages/models/src/index.ts`: change. Export `listModels`, `streamReply` and their types only.
- `packages/models/AGENTS.md`: change. Document the public API.

## Behaviour

- No pi-ai type appears in the public API. Callers see only `protocol` types and this package's own types.
- Cancellation: `options.signal` aborts the stream and yields nothing further.
- Credentials are pi-ai's: environment variables for now. A stored credential file is a later card.

## Acceptance

- [ ] `npm run check` passes; dependency-cruiser shows `pi-ai` imported only here.
- [ ] Tests cover text, tool call, rate-limit error, and abort.
- [ ] Manual check, written in the PR: with `OPENAI_API_KEY` or `ANTHROPIC_API_KEY` set, a 10-line script using `streamReply` prints a streamed reply.

## Out of scope

- OAuth logins, a credential store, local model discovery (later cards).
- Retries; `core` decides those.
