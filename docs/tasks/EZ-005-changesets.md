---
id: EZ-005
title: Release notes from changesets
milestone: M0
package: root
status: ready
size: S
depends_on: [EZ-001]
---

## Goal

Every change to a published package carries a changeset, and a release tag produces GitHub release notes from `CHANGELOG.md` with no hand editing.

## Files

- `.changeset/config.json`: create. `access` public, `baseBranch` `main`, `fixed` set to all `@ezcode/*` packages so they share one version.
- `.changeset/README.md`: create. Three lines: what a changeset is, `npx changeset`, and a link to `CONTRIBUTING.md`.
- `scripts/changelog.mjs`: create. After `changeset version`, copies the new version's section from `packages/cli/CHANGELOG.md` into the root `CHANGELOG.md` under `## <version>`, above the previous release and below `## Unreleased`.
- `package.json`: change. Exact dev dependency `@changesets/cli`; script `version` runs `changeset version && node scripts/changelog.mjs`.
- `.github/workflows/ci.yml`: change. On pull requests, run `npx changeset status --since=origin/main` so a package change without a changeset fails.
- `package-lock.json`: change, by npm.

## Behaviour

- After `npm run version`, the root `CHANGELOG.md` has a `## <version>` section, and `node scripts/release-notes.mjs v<version>` prints it; `.github/workflows/release.yml` already uses that script.

## Acceptance

- [ ] A PR that edits a file in `packages/` without a changeset fails CI.
- [ ] A PR that edits only docs passes without one.

## Out of scope

- Publishing to npm; that arrives with v0.1.
