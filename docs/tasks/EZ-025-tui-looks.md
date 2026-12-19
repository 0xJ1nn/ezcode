---
id: EZ-025
title: Add the TUI kit and the three looks
milestone: M1
crate: ez-tui
status: draft
size: M
depends_on: [EZ-020]
---

## Goal

`ez-tui` has the looks (Void, Paper and 16 colours) and the first kit parts the screen designs are built from, so screens can be ported part by part.

## Files

- `crates/ez-tui/src/theme/looks.rs`: create. The three looks, with every colour copied from the screen designs.
- `crates/ez-tui/src/theme/detect.rs`: create. Truecolor, 256 and 16-colour detection; Void or Paper from the terminal's background where it reports one.
- `crates/ez-tui/src/kit/pane.rs`, `kit/button.rs`, `kit/key_bar.rs`, `kit/scroll.rs`, `kit/toast.rs`: create. Each draws the part exactly as the designs do: rounded box corners, the scrollbar thumb on the border, the reversed focused button, the toast with its marker.
- `crates/ez-tui/tests/snapshots/`: create. Each part rendered into ratatui's `TestBackend` as text, per look.

## Behaviour

- Characters, spacing and tones match the designs at 160, 120 and 80 columns.
- In the 16-colour look only the terminal's own palette is used.

## Dependencies

- `ratatui` and `crossterm`. Exact versions, approved in the PR.

## Acceptance

- [ ] Snapshot tests for each part in each look.
- [ ] The PR shows each part from the design and from the build side by side.

## Out of scope

- Screens; each screen is its own card.

This card becomes `ready` when a maintainer adds the Batch 1 screen designs to the repo and links them here.
