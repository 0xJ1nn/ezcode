# ez-tui

Layer 4, the full-screen terminal UI on ratatui and crossterm: the transcript, the stage, the crew list, dialogs, the mouse and the keys.

## Belongs here

- One loop over three inputs: terminal events, `ez-core` events and animation ticks.
- The modules the architecture names: `app.rs`, `store/`, `commands/`, `input/`, `theme/`, `kit/`, `session/`, `dialogs/`, `screens/` and `layout/`.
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

Tabs, the bottom bar, tokens, tools and thinking each own a module under `src/styles/`. A style is one unit struct in its own file implementing the element's trait. The element's `mod.rs` builds the plain view struct from app state, and `src/styles/mod.rs` holds the only match from the config enum to the trait object and the list Settings shows.

Adding a style takes four edits:

1. One variant in the element's enum in `crates/ez-core/src/styles.rs`.
2. One new file under `crates/ez-tui/src/styles/<element>/`.
3. One match arm in `crates/ez-tui/src/styles/mod.rs`.
4. One entry in that element's style list.

No screen or other module matches on a style; facts another part needs come from trait methods.
