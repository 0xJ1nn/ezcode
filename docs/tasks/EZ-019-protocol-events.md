---
id: EZ-019
title: Add the protocol events
milestone: M0
crate: ez-protocol
status: ready
size: M
depends_on: [EZ-015]
---

## Goal

The event types every surface renders, as Rust types with serde and a generated JSON Schema, so `ez-core`, `ez-tui`, print and JSON modes, and later `ez-server` agree on one contract.

## Files

- `crates/ez-protocol/Cargo.toml`, `crates/ez-protocol/AGENTS.md`, `crates/ez-protocol/src/lib.rs`: create.
- `crates/ez-protocol/src/event.rs`: create. `pub enum Event`, serialized with `#[serde(tag = "type")]` and these tags:
  - `session.started`: `session_id`, `cwd`, `model` (`{ provider, id }`), `at` (RFC 3339 string).
  - `message.user`: `session_id`, `message_id`, `text`.
  - `message.delta`: `session_id`, `message_id`, `text` (a streamed chunk).
  - `message.done`: `session_id`, `message_id`, `usage` (`{ input_tokens, output_tokens, cache_read_tokens }`).
  - `status`: `session_id`, `member` (the crew member's role), `state` (`idle`, `thinking`, `tool`, `needs_you`).
  - `tool.call`: `session_id`, `call_id`, `name`, `input` (any JSON).
  - `tool.result`: `session_id`, `call_id`, `result` (`{ "type": "ok", output }` or `{ "type": "error", message }`).
  - `session.error`: `session_id`, `message`, `retryable`.
- `crates/ez-protocol/src/parse.rs`: create. `pub fn parse_event(json: &str) -> Result<Event, ParseError>`.
- `crates/ez-protocol/schema/event.json`: create. Generated.
- `crates/xtask/src/main.rs`: change. Add `cargo xtask schema`, which writes the schema file.

## Behaviour

- Field names are snake_case on the wire. Unknown fields and unknown tags are errors (`deny_unknown_fields`).
- `ParseError` names the failing path and never panics.
- A test regenerates the schema in memory and fails if it differs from `schema/event.json`, telling the contributor to run `cargo xtask schema`.

## Dependencies

- `serde` and `serde_json`: (de)serialization. `schemars`: the JSON Schema from the same types. `thiserror`: the error type. Exact versions, approved in the PR.

## Acceptance

- [ ] Tests cover one valid and one invalid value for each event, an unknown tag and an unknown field.
- [ ] Removing a match arm for any event in a test `match` fails to compile.
- [ ] `cargo xtask layers` places `ez-protocol` in layer 1.

## Out of scope

- Config and server wire types; later cards add them.
