---
id: EZ-000
title: short imperative title
milestone: M0
crate: ez-protocol
status: draft
size: S
depends_on: []
---

## Goal

One or two sentences: what exists after this card that did not before, and who it is for.

## Files

- `crates/<crate>/src/<module>.rs`: create. What it holds, with its tests in a `#[cfg(test)] mod tests` at the bottom.

## Behaviour

- Precise statements of what the code does, including edge cases and errors.

## Dependencies

- New crates this card needs, each with its exact version and what it does that our own code cannot. The PR asks for approval. "None" if there are none.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] `cargo test -p <crate>` passes, with tests for each behaviour above.
- [ ] A concrete, runnable check specific to this card.

## Out of scope

- Things a keen contributor might add here but should not.
