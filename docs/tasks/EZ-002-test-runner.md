---
id: EZ-002
title: Add the Vitest test runner
milestone: M0
package: root
status: ready
size: S
depends_on: [EZ-001]
---

## Goal

One Vitest setup for the whole monorepo, so `npm test` runs every package's tests and each package can run its own.

## Files

- `vitest.config.ts`: create. `test.projects` set to `["packages/*", "apps/*"]`; coverage with the `v8` provider, reporting text and lcov.
- `package.json`: change. Add the exact `vitest` and `@vitest/coverage-v8` dev dependencies and the scripts `test` (`vitest run`) and `test:watch` (`vitest`).
- `package-lock.json`: change, by npm.

## Behaviour

- `npm test` passes with zero test files while no packages exist.
- `npm test -w @ezcode/<name>` will run one package's tests once packages exist.

## Acceptance

- [ ] `npm test` exits 0 on the repo as it is.
- [ ] A temporary `packages/demo/src/a.test.ts` with a failing assertion makes `npm test` exit non-zero. Delete it before committing.

## Out of scope

- Coverage thresholds; each package sets its own when it has code.
