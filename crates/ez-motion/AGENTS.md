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
