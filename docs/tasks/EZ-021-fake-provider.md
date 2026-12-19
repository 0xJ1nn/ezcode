---
id: EZ-021
title: Add the fake model provider
milestone: M1
crate: ez-models
status: ready
size: S
depends_on: [EZ-019, EZ-020]
---

## Goal

Every crate can test model-driven behaviour with no network and no keys, by scripting what a model says.

## Files

- `crates/ez-models/src/provider.rs`: create. `pub trait Provider` with `fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send`, and the `Request` type (model id, messages, tools).
- `crates/ez-models/src/fake.rs`: create, behind a `fake` cargo feature. `FakeProvider::new(script: Vec<FakeTurn>)`, where `FakeTurn` is `Text(Vec<String>)`, `Tool { name, input }` or `Error { message, retryable }`.
- `crates/ez-models/src/lib.rs`: change. Export `Provider`, `Request` and, with the feature, `fake`.

## Behaviour

- Each call to `stream` consumes the next turn and yields the same `ez-protocol` events the real adapters yield: `message.delta` per chunk then `message.done`, or a `tool.call`, or a `session.error`.
- Usage counts one token per chunk, so tests can assert on it.
- A call after the script is exhausted yields `session.error` with `fake provider script exhausted`.
- `requests()` returns every request received, for assertions.

## Dependencies

- `futures-core` for `Stream`; `tokio` with the `sync` feature. Exact versions, approved in the PR.

## Acceptance

- [ ] `cargo test -p ez-models --features fake` covers text, tool, error and exhaustion.
- [ ] Another crate can use it as a dev-dependency with `features = ["fake"]`.

## Out of scope

- Simulated latency or random failures.
