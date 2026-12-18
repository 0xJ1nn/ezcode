---
id: EZ-007
title: Create the M1 package skeletons
milestone: M0
package: all
status: ready
size: M
depends_on: [EZ-001, EZ-002, EZ-003]
---

## Goal

Empty but valid workspaces for every package v0.1 needs, each with the files the rules require, so feature cards only add code.

## Files

For each of `protocol`, `models`, `core`, `tools`, `motion`, `tui`, `cli`:

- `packages/<name>/package.json`: create. Name `@ezcode/<name>`, `"type": "module"`, `"version": "0.0.0"`, `exports` pointing at `./dist/index.js` with types, `files: ["dist"]`, scripts `build` (`tsc -b`) and `test` (`vitest run`). Dependencies only on lower-layer `@ezcode/*` packages it will need, with `"*"` workspace versions.
- `packages/<name>/tsconfig.json`: create. Extends `../../tsconfig.base.json`, `rootDir` `src`, `outDir` `dist`, references to its `@ezcode/*` dependencies.
- `packages/<name>/src/index.ts`: create. A one-line doc comment for the package and `export {};`.
- `packages/<name>/AGENTS.md`: create. At most 40 lines: what the package does (from `docs/architecture.md`), its public API (none yet), what it may import, its test rules, and anything special. `models`, `core` and `tui` state that they are the only importer of their pi package.

Also:

- `packages/cli/package.json`: `"bin": { "ez": "./dist/bin.js" }` and `packages/cli/src/bin.ts` printing the version from `package.json` for `ez --version`.
- `packages/protocol/package.json`: exact `zod` dependency.
- `tsconfig.json`: change. Reference all seven packages.
- `package-lock.json`: change, by npm.

## Behaviour

- `npm run build -ws` succeeds. `node packages/cli/dist/bin.js --version` prints `0.0.0`.

## Acceptance

- [ ] `npm run check` passes, including knip and dependency-cruiser.
- [ ] `node scripts/check-repo.mjs` passes, so every package has `AGENTS.md` and `package.json`.
- [ ] `node packages/cli/dist/bin.js --version` prints `0.0.0`.

## Out of scope

- Any real feature code, and the pi dependencies (added by the adapter cards).
- `agents`, `memory`, `skills`, `extensions`, `server`; they get skeletons with their milestones.
