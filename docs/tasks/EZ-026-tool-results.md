---
id: EZ-026
title: Carry tool calls and results in a request
milestone: M1
crate: ez-models
status: done
size: M
depends_on: [EZ-022]
---

## Goal

A request can hold the tools the model called and what they returned, so the turn loop can send a tool's answer back and the model can carry on.

## Files

- `crates/ez-models/src/provider.rs`: change. `Message` becomes an enum with one variant per kind of message, and `ToolCall` is added. `Role` goes away.
- `crates/ez-models/src/chat_request.rs`: create. Building the Chat Completions request body, moved out of `openai_chat.rs`, with its tests.
- `crates/ez-models/src/openai_chat.rs`: change. Uses the moved function.
- `crates/ez-models/src/fake.rs`: change. Its test builds a message in the new shape.
- `crates/ez-models/src/lib.rs`: change. Declares the module.
- `docs/third-party.md`: change. Names the moved file.

## Behaviour

- A message is a system text, a user text, a model reply with its text and tool calls, or the result of one call.
- A model reply with tool calls is sent as `tool_calls`, with each call's arguments as a JSON string. Its `content` is null when it said nothing.
- A reply without tool calls has no `tool_calls` field, because some servers reject an empty list.
- A tool result is sent with the `tool` role and the call's id. Output that is a string is sent as it is; any other output is sent as JSON. Empty output is sent as `(no output)`. A failure is sent as `error: ` and its message.
- Messages keep their order.

## Dependencies

- None.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] `cargo test -p ez-models --all-features` passes, with a test for each behaviour above.

## Out of scope

- The turn loop that runs the tools; `ez-core` gets it in a later card.
- Images and other attachments in messages.
- The other API formats.
