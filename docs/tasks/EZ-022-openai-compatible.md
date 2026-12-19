---
id: EZ-022
title: Stream from OpenAI-compatible chat APIs
milestone: M1
crate: ez-models
status: ready
size: M
depends_on: [EZ-021]
---

## Goal

ez can talk to every provider that speaks the OpenAI Chat Completions format (OpenRouter, DeepSeek, Zhipu, Moonshot, Ollama, LM Studio and others), which is the first of the six API formats and covers most free and local models.

## Files

- `crates/ez-models/src/openai_chat.rs`: create. A `Provider` for the Chat Completions streaming format: building the request, reading server-sent events, mapping them to `ez-protocol` events. Ported from pi's handling of the same format where useful, with the source path, commit and MIT notice at the top.
- `crates/ez-models/tests/openai_chat.rs`: create. Runs against recorded streams in `crates/ez-models/tests/streams/`.
- `docs/third-party.md`: create or change. pi's license notice, if code was ported.

## Behaviour

- Text, tool calls (including arguments split across chunks), usage and cache-read tokens map to `message.delta`, `tool.call` and `message.done`.
- HTTP 429 and 5xx become a retryable `session.error`; 401 and 403 a non-retryable one that names the provider and says to check the key.
- A stream that ends without `[DONE]` ends with a retryable `session.error`.
- The base URL and the key come from the caller; this module reads no config and no environment.

## Dependencies

- `reqwest` with `rustls` and `stream`, and `tokio`. Exact versions, approved in the PR.

## Acceptance

- [ ] Tests replay recorded streams for plain text, one tool call, parallel tool calls, a 429 and a cut-off stream, with no network.
- [ ] `cargo xtask check` passes.

## Out of scope

- The other five formats, logins and the model catalog; later cards add them.
