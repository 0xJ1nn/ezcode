# Task cards

Every piece of planned work is a card: one Markdown file, small enough for one PR, written so that a person or a model can finish it without asking anything else. Cards are the only planning documents in this repo.

## Picking a card

1. Choose a card with `status: ready` whose `depends_on` cards are all `done`.
2. Comment on its issue to claim it, then follow [`AGENTS.md`](../../AGENTS.md), "How to work".
3. In your PR, set the card's `status` to `done`. A card is finished when that PR merges.

## Statuses

| Status | Meaning |
|---|---|
| `draft` | Being written. Do not start it. |
| `ready` | Complete and unblocked once its dependencies are done. |
| `doing` | Claimed in its issue. |
| `done` | Merged. The card stays as the record of what was asked. |

## Sizes

`S` is under 150 changed lines, `M` under 400. Anything bigger is split before it becomes `ready`.

## Writing a card

Copy [`TEMPLATE.md`](TEMPLATE.md) to `EZ-<next number>-<two-or-three-words>.md`. A card is `ready` only when:

- **Files** lists every file to create or change, and nothing outside them is needed;
- **Acceptance** is a list of checks someone can run, not opinions;
- **Out of scope** names what a keen contributor might add but should not.

## Index

| Card | Milestone | Package | Size | Status |
|---|---|---|---|---|
| [EZ-001](EZ-001-workspace-root.md) workspace root | M0 | root | S | ready |
| [EZ-002](EZ-002-test-runner.md) test runner | M0 | root | S | ready |
| [EZ-003](EZ-003-boundary-checks.md) boundary and dead-code checks | M0 | root | M | ready |
| [EZ-004](EZ-004-git-hooks.md) git hooks and commit lint | M0 | root | S | ready |
| [EZ-005](EZ-005-changesets.md) changesets and release notes | M0 | root | S | ready |
| [EZ-006](EZ-006-protocol-events.md) protocol events | M0 | protocol | M | ready |
| [EZ-007](EZ-007-package-skeletons.md) M1 package skeletons | M0 | all | M | ready |
| [EZ-008](EZ-008-site-pages.md) site on Cloudflare Pages | M0 | site | S | ready |
| [EZ-010](EZ-010-fake-provider.md) fake provider | M1 | models | S | ready |
| [EZ-011](EZ-011-models-adapter.md) models adapter | M1 | models | M | ready |
| [EZ-013](EZ-013-motion-frames.md) motion frame functions | M1 | motion | M | ready |
| [EZ-014](EZ-014-read-tool.md) read tool | M1 | tools | S | ready |
