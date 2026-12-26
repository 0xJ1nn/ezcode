# ez-motion

Layer 3, the loader library: ASCII 3D, spinners, scenes and progress as pure frame functions, ported from the brand's own code.

## Belongs here

- A loader as a function from a frame number and a size to a string or a cell grid.
- The scenes and transitions a surface plays while it waits.
- Tests that pin a few frames as text, so motion cannot change by accident.

## Does not belong here

- The terminal: no crossterm, no ratatui backend, no clock. `ez-tui` ticks and draws.
- Layout, dialogs and keys: `ez-tui`.
- A dependency on any crate of a higher layer.

## Rules

- A frame is a pure function of its inputs; the caller owns timing and drawing.
- Ported motion names its upstream file, commit and license at the top, with the notice in `docs/third-party.md`.
- The design's frames are copied exactly, not reinterpreted.

## The scenes of Home

`src/scenes/table.rs` lists every scene with its size, where it is seen from and what draws it. Home shows one of them for a whole run. Adding a scene takes three edits:

1. One function in the module it belongs to, such as `goals.rs`: the distance to the nearest surface, or the cells of a frame. Exactly one part is the accent and stands for ez.
2. One row in `table.rs`.
3. One file in `tests/scenes/` with the design's frames 17 and 50 at 76 by 12, each row as its characters and its tones.
