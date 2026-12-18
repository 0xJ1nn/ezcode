---
id: EZ-003
title: Enforce layers and catch dead code
milestone: M0
package: root
status: ready
size: M
depends_on: [EZ-001]
---

## Goal

Machines enforce the architecture: imports only point down the layers, pi packages are imported only in their adapters, and unused files, exports and dependencies fail the build.

## Files

- `.dependency-cruiser.cjs`: create. Rules, all `severity: "error"`:
  - `no-upward-imports`: layer 1 is `protocol`; layer 2 `core`, `models`, `tools`; layer 3 `agents`, `memory`, `skills`, `extensions`, `motion`; layer 4 `cli`, `tui`, `server`, `apps/desktop`. A package may not import a package of a higher layer.
  - `no-deep-imports`: from another package, only its root entry (`@ezcode/<name>`) may be imported.
  - `pi-ai-only-in-models`, `pi-agent-core-only-in-core`, `pi-tui-only-in-tui`.
  - `no-circular`.
- `knip.json`: create. Workspaces for `packages/*` and `apps/*`, entry `src/index.ts`, project `src/**/*.ts`; ignore `scripts/**` and `site/**`.
- `package.json`: change. Add exact `dependency-cruiser` and `knip` dev dependencies. Extend `check` to also run `depcruise packages apps --config .dependency-cruiser.cjs` and `knip`.
- `package-lock.json`: change, by npm.

## Behaviour

- Both tools pass on an empty `packages/` folder.
- Each rule's error message names the rule in `AGENTS.md` that it enforces.

## Acceptance

- [ ] `npm run check` passes on the repo as it is.
- [ ] With two temporary packages, `protocol` importing `@ezcode/core` fails `no-upward-imports`. Delete them before committing.
- [ ] An exported function that nothing imports fails knip.

## Out of scope

- Creating real packages (EZ-007).
