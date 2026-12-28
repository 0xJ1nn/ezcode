# ezcode

Layer 4, the desktop app: one native window onto the running sessions, drawn with [Rune](https://github.com/anomalyco/rune). Today it is a library and an example with a sample session. It does not connect to the server yet.

## Belongs here

- `window.rs`: what one window knows, its clock, and how its sheets lie on the desk.
- `session.rs`: what the window shows of a session, as plain data.
- `sidebar.rs`, `sheet.rs`, `conversation.rs`, `prompt.rs`: the parts of the window.
- `look.rs`: the colours and type of the design. `icons.rs`: its icons.
- `background.rs` and `background.wgsl`: the light behind the conversation. `dots.rs` and `shine.rs`: what else moves.
- `examples/design.rs`: the design's sample session, in every theme and texture.

## Does not belong here

- Anything a session does: `ez-server`. Finding the server and staying connected: `ez-client`.
- Messages: `ez-protocol`.
- The desktop tools that a session uses: `ez-desktop`.

## Rules

- May use `ez-protocol` and `ez-client` of ours, and nothing of the engine.
- The design is ported, not redrawn: sizes, colours, type, timing and curves are its own values. Icons are its own files.
- A conversation is built row by row as it comes into view, so a long one costs the same as a short one.
- Nothing moves by itself while the window is hidden, or while the system asks for less motion. A window at rest without a background asks for no frame.
- Every control has a name and a role for screen readers. A button that does nothing yet calls `parts::later`.

## Look at it

`cargo run -p ezcode --example design` opens the window. `--scene black` picks a theme or a texture, `--list-scenes` names them, and `--scene silver --size 1440x900 --scale 2 --snap window.png` draws a picture without a window.
