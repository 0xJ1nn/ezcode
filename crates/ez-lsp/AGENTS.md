# ez-lsp

Layer 3, code checks: asks the language servers of this computer what is wrong with the code after a model changed it.

## Belongs here

- `known.rs`: the servers `ez` knows, and what the user's config changes about them.
- `message.rs`: messages to and from a server, with the length in front.
- `process.rs`: starting a server's program, and ending it with everything it started.
- `last_words.rs`: what a server prints beside its messages, kept to say why it ended.
- `server.rs`: one server that runs, and waiting until it is done with a change.
- `requests.rs`: what is sent to a server, and the answers to what it asks.
- `dispatch.rs`: the tasks that read from a server and write to it.
- `sync.rs`: telling a server which files changed.
- `uri.rs`: file paths as the addresses a server uses.
- `findings.rs`: what a server has said so far, and whether it is done.
- `checks.rs`: `ez_core::CodeChecks` for a session: which server a file belongs to, and what the user is told.

## Does not belong here

- Deciding when code is checked, and what the model reads: `ez-core`.
- The sandbox a server runs in: `ez-server` hands over the command that starts it.
- Installing servers. `ez` uses the ones that are there.

## Rules

- A server is a guest. One that is missing, crashes, hangs or floods costs one line, and the turn goes on.
- Only errors are passed on, no warnings.
- An answer from before the change is never passed on as if it were about the code as it is now.
- Tests talk to a server made in the test, over a pipe in memory with paused time.
