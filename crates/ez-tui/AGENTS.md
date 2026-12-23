# ez-tui

Layer 4, the full-screen terminal UI on ratatui and crossterm: the transcript, the stage, the crew list, dialogs, the mouse and the keys.

## Belongs here

- One loop that sleeps until a terminal event, an `ez-core` event or the next moving frame.
- The modules the architecture names: `app/`, `store/`, `commands/`, `input/`, `prompt/`, `markdown/`, `styles/`, `screens/`, `layout/`, `kit/` and `theme/`.
- One state enum per screen, drawn by a pure function of that state into ratatui's buffer.

## Does not belong here

- The turn loop, permissions or config: `ez-core`, whose events this crate only renders.
- Loader frames: `ez-motion`.
- Argument parsing, print mode or JSON mode: the `ez` binary.

## Rules

- Screens are ported from the design, cell by cell, in the ez dark, ez light, ez mono and 16-colour looks.
- Every action is a command in the registry, with a key, a click target and a palette entry.
- A screen test renders into ratatui's `TestBackend` and compares the frame, as text, with a checked-in snapshot.

## Adding an element style

Tabs, the bottom bar, tokens, tools and thinking each own a module under `src/styles/`. A style is one unit struct in its own file implementing the element's trait. The element's `mod.rs` builds the plain view struct from app state and keeps `STYLES`, the table that ties each config value to its name in Settings and its drawing code.

Adding a style takes three edits:

1. One variant in the element's enum in `crates/ez-core/src/styles.rs`.
2. One new file under `crates/ez-tui/src/styles/<element>/`.
3. One row in that element's `STYLES` table.

No other code names a style: screens call `STYLES.look(..)`, Settings walks `ELEMENTS`, and facts another part needs are trait methods.
