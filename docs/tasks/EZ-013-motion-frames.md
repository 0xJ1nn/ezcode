---
id: EZ-013
title: Port the first ten loaders as frame functions
milestone: M1
package: motion
status: ready
size: M
depends_on: [EZ-007]
---

## Goal

The terminal's loading and thinking animations exist as pure functions from time to text, so the TUI, the CLI's print mode and tests can all use them.

## Files

- `packages/motion/src/loader.ts`: create. `type Loader = { id: string; label: string; fps: number; frame(t: number, width: number): Cell[][] }` where a `Cell` is `{ ch: string; tone: "ink" | "dim" | "accent" }`.
- `packages/motion/src/loaders/<id>.ts`: create ten, one file each:
  - `braille`: the classic braille spinner, one cell.
  - `dots`: three dots filling and emptying.
  - `bar`: an indeterminate bar sweeping left to right.
  - `pulse`: a block that steps through the shade ramp ` ░▒▓█` and back.
  - `wave`: a sine wave of block heights across the width.
  - `orbit`: a dot circling a centre point.
  - `scan`: a bright column sweeping over dim text.
  - `matrix`: falling characters, seeded from `t`.
  - `cube`: the raised cube rotating, ray-marched to ASCII as in `scripts/hero-svg.mjs`.
  - `crew`: three spheres for three agents, as in `site/assets/ascii.js`, with the active agent in the accent tone.
- `packages/motion/src/loaders/<id>.test.ts`: create one per loader.
- `packages/motion/src/registry.ts`: create. `loaders` (the ten, in order) and `getLoader(id)`, returning a result union.
- `packages/motion/src/index.ts`: change. Export the types, `loaders` and `getLoader`.

## Behaviour

- Frame functions are pure: no timers, no I/O, no randomness except from a seed derived from `t`.
- Every frame is exactly `width` cells wide on every row, for widths 8 to 200.
- A frame renders in under 2 ms at width 80.

## Acceptance

- [ ] Snapshot tests of each loader at `t = 0, 250, 1000` and width 40, as plain text.
- [ ] A test asserts the width rule for every loader.
- [ ] A benchmark test asserts the 2 ms budget for `cube` and `crew`.

## Out of scope

- Rendering to the terminal and colour codes; `tui` maps tones to colours.
- The other loaders; later cards port them in batches of ten.
