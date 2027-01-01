# ez-protocol

Layer 1, the contracts every other crate shares: events, messages, config and wire types as Rust types, with the JSON Schema generated from them. It has no behaviour beyond reading and writing those types.

## Belongs here

- The events a session publishes, one variant per state change on the wire.
- What a window and the server send each other, the config a user writes, and the list of models.
- Where the user's folders are, which every program of ez has to agree on.
- Types that cross a trust boundary: a session log line, a model stream, a config file, an HTTP body.
- The generated schema under `schema/`, kept in step with the types.

## Does not belong here

- Anything that reads a file, calls a model or draws a screen: types only.
- A dependency beyond serde, serde_json, schemars and thiserror.

## Rules

- The wire names are snake_case and stable; the Rust name follows `AGENTS.md`, the wire name is set with serde.
- An unknown field or an unknown tag is an error, so a typo fails loudly instead of being dropped.
- Every event keeps a valid and an invalid test value, and a test match over the variants, so adding one cannot skip either.
- `tests/wire.rs` spells out every line a window and the server send each other. A line that changes there raises `WIRE`.
- `schema/event.json` is generated: change the types, then run `cargo xtask schema`.
