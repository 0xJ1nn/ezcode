# ez-core

Layer 2, the engine's centre: a session, the turn loop that drives it, the permission check every tool call passes, config loading, checkpoints for rewind, and the event bus.

## Belongs here

- The turn loop: a message in, a model stream through, tool calls out, events published.
- Permissions, and the permission modes a user chooses between.
- Config loading from the project and the user's directory, and the secret store.
- Checkpoints, so a session can be rewound.
- The event bus: every state change as an `ez-protocol` event.
- The moments of a turn at which hooks have a word, and what their word does. What they are and how they run is given to a session.
- Running guest work in its own task with a silence limit, bounded memory and overflow to disk.

## Does not belong here

- Calling a provider or decoding its stream: `ez-models`.
- Running a tool: `ez-tools`, inside `ez-sandbox` where it applies.
- Drawing anything: a surface renders events and never reaches into this crate.

## Rules

- Every state change is an `ez-protocol` event on the bus, so any surface can show the same session.
- Secrets go through the secret store and never into a log, an event or an error message.
- A session's JSONL log is the record; everything else about it can be rebuilt from there.
