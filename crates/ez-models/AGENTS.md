# ez-models

Layer 2, the engine's door to model providers: logins and their tokens, the model catalog, and streaming over the API formats providers share, including local models through Ollama and LM Studio.

## Belongs here

- Provider login, token refresh and the model catalog.
- One streaming decoder per API format, so a new provider is a table entry rather than a new code path.
- The fake provider the tests use, so no test reaches a network or a real model.

## Does not belong here

- The turn loop, sessions, permissions or config: those are `ez-core`.
- Running a tool: a stream names a call, `ez-tools` makes it.
- Wire types another crate shares: those are `ez-protocol`.
- Anything a screen draws: `ez-tui` renders the events instead.

## Rules

- No test talks to a network, a real key or a real model; the fake provider answers.
- A ported adapter names its upstream path and commit at the top of the file, and its license notice is in `docs/third-party.md`.
