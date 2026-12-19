---
id: EZ-024
title: Port the first loaders to ez-motion
milestone: M1
crate: ez-motion
status: draft
size: M
depends_on: [EZ-020]
---

## Goal

The terminal's loading and thinking animations exist as pure functions from time to cells, ported from the brand's own loader library, so the TUI, print mode and tests all show the same frames the brand does.

## Files

- `crates/ez-motion/src/loader.rs`: create. `pub struct Loader { id, label, fps, frame: fn(t_ms: u64, width: u16, height: u16) -> Frame }`, where a `Frame` is rows of `Cell { ch: char, tone: Tone }` and `Tone` is `Ink`, `Dim` or `Accent`.
- `crates/ez-motion/src/loaders/<id>.rs`: create one per loader the screen designs use first: `torus`, `raised`, `scan`, `crew`, `braille`, `bar`, `links`, `decode`.
- `crates/ez-motion/tests/frames/`: create. Reference frames exported from the brand library in a browser at fixed times, as text.
- `crates/ez-motion/src/lib.rs`: change. Export the types and a registry.

## Behaviour

- Each port reproduces the brand library's frame for the same time, size and character aspect, character for character. Constants, ramps and timings are copied, not re-derived.
- Frame functions are pure: no timers, no I/O, no randomness except from a seed derived from `t`.
- A frame renders in under 2 ms at 80 by 24.

## Dependencies

- None.

## Acceptance

- [ ] Each loader's frames at `t = 0, 250, 1000` match the exported reference frames exactly.
- [ ] A test asserts the 2 ms budget for `torus` and `crew`.

## Out of scope

- Colour codes; `ez-tui` maps tones to the look's colours.
- The rest of the library; later cards port it in batches.

This card becomes `ready` when a maintainer adds the brand loader library's source to the repo and the reference frames are exported from it.
