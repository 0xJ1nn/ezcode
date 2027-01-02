# ezcode

Layer 4, the desktop app: one native window onto the running sessions, drawn with [Rune](https://github.com/anomalyco/rune). The program is `ezcode-desktop`. It starts or joins the background server with the `ez` beside it or on the path.

## Belongs here

- `app.rs`: the window itself and how its sheets lie on the desk. `start.rs`: opening it on your sessions.
- `window.rs`: what one window knows, what you do in it, and its clock.
- `server.rs`: the way to the server. `shell.rs`: your shell's variables, for a window without a terminal. `live.rs`: what the server has said, with `live/hear.rs` for taking news in and `live/tell.rs` for passing on what you do.
- `tale.rs`: turns the events of a session into the parts of a conversation, with `tale/steps.rs` for what was done, `tale/plan_mode.rs` for what became of each plan and `tale/writing.rs` for an answer that is still written. `plan_card.rs`: the plan in the conversation. `session.rs`: those parts, as plain data. `talk.rs`: their order, and the name each keeps for as long as it is there.
- `sidebar.rs`, `rail.rs`, `rail_lists.rs`, `sheet.rs`, `home.rs`, `conversation.rs`, `answer.rs`, `steps.rs`, `prompt.rs`, `menu.rs`, `effort.rs`: the parts of the window, including the far-left icon rail and contextual section column.
- `crew_sprites.rs`, `crew_view.rs`, `crew_state.rs`, `crew_page.rs`, `crew_roles.rs`, `crew_member.rs`, `crew_new.rs`, `chats_page.rs`, `meeting_page.rs`, `ext_page.rs`, `own_look_page.rs`, `extensions.rs`, `schedules_page.rs`: exported 3D crew sprite sheets rendered with `El::pixels` + `live_offset`, Crew overview/roles/member/creation views, Group Chats and four-phase Meetings, full-page Extensions/Themes/Your-own-look, Schedules, Vault, and Needs You views.
- `panel.rs`: the side panel, its views and the frame of its cards. `review.rs`: the view in which you read what changed. `diff.rs`: a difference as numbered lines. `files.rs`: the view with the files of the project. `cards.rs`: what the cards say. `spend.rs`: the card that says what the work costs. `pictures.rs`: the pictures on them. `board.rs`: their order and sizes, and the file that keeps them. `widgets.rs`: the sheet in which you choose them, and the note. `facts.rs`: what the cards know that the conversation does not show.
- `commit.rs`: the Commit button and what it asks the session for.
- `trouble.rs`: what went wrong with a provider, and what helps. `connect.rs`: what you type to connect one, and what it said. `providers.rs`: the list of them. `key_form.rs`: the form of one. `signal.rs`: the bars between ez and a provider, which all of these draw.
- `offers.rs`: which models and levels can be chosen. `words.rs`, `times.rs`: how things are said.
- `style.rs`: how you want the window to look, and the file that keeps it. `appearance.rs`: the sheet you choose it in. `find.rs`: the search. `over.rs`: how a sheet opens over the window.
- `look.rs`: the colours and type of the design. `icons.rs`: its icons.
- `background.rs`, `light.wgsl` and `background.wgsl`: the light behind the conversation. `effort.wgsl`: the picture of the effort. `dots.rs` and `shine.rs`: what else moves.
- `examples/design/`: the design's sample session, in every theme, texture and menu.

## Does not belong here

- Anything a session does: `ez-server`. Finding the server and staying connected: `ez-client`.
- Messages: `ez-protocol`.
- The desktop tools that a session uses: `ez-desktop`.

## Rules

- May use `ez-protocol` and `ez-client` of ours, and nothing of the engine.
- The design is ported, not redrawn: sizes, colours, type, timing and curves are its own values. Corners go through `Look::corner`, since you can make them rounder. Icons are its own files.
- A conversation is built row by row as it comes into view, so a long one costs the same as a short one.
- What you read stays where it is. `live/tests/steady.rs` notes where every row stands in every frame; a change to the conversation adds its scene there.
- Nothing moves by itself while the window is hidden, or while the system asks for less motion. A window at rest without a background asks for no frame.
- Every control has a name and a role for screen readers.
- A part of the design that nothing stands behind yet is drawn only when `Window::whole` is set, as in the sample. Its buttons call `parts::later`.
- An event the window does not know is no reason to stop: match on the messages of `ez-protocol`, and leave out what this window has no part for.

## Look at it

`cargo run -p ezcode --example design` opens the window. `--scene black` picks a theme or a texture, `--list-scenes` names them, and `--scene silver --size 1440x900 --scale 2 --snap window.png` draws a picture without a window.

`cargo run -p ezcode --features rune/tooling --bin ezcode-desktop -- --realtime --script taps.json --out pictures --frames 300` goes through your own sessions without a window. Set `XDG_CONFIG_HOME` and `XDG_STATE_HOME` to try it apart from them.
