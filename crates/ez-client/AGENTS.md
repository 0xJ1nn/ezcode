# ez-client

Layer 4, a window's way to the running sessions: finding the background server, starting it when none runs, connecting again when it ends, and keeping what the user did until there is a way. The terminal uses it; every other window does too.

## Belongs here

- `place.rs`: the server's folder and the files in it, for both sides.
- `connect_unix.rs` and `connect_windows.rs`: everything that differs between systems on the window's side.
- `call.rs`: greeting the server and starting one.
- `link/`: one window's connection.
- `reading/`: a reply in blocks and runs, a tool call in a few words, the to-do list. Text only: each window draws it its own way.

## Does not belong here

- Running a session: `ez-server`. A window passes in the host to use when no server can be reached.
- Anything drawn, and what only one kind of window does, such as the clipboard.
- The messages themselves: `ez-protocol`.

## Rules

- Depends on `ez-protocol` only, and on `ez-sandbox` for closing the folder to other users on Windows. A window stays light because of it.
- A window never waits for the connection.
