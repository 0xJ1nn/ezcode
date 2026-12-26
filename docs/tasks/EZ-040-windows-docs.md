---
id: EZ-040
title: Name Windows support in the public docs
milestone: M1
crate: repo
status: ready
size: S
depends_on: [EZ-036, EZ-037, EZ-038, EZ-039]
---

## Goal

After the full Windows release check passes, the README, roadmap, site and changelog describe v0.1 as supporting macOS, Linux and Windows.

## Files

- `README.md`: change. Include Windows in the supported systems, build from source and install instructions, and program size.
- `docs/roadmap.md`: change. Move Windows out of v1.0 and into the v0.1 row, and name the Windows build among the v0.1 builds.
- `site/index.html`, `site/docs/index.html`, `site/docs/sessions.html`: change. Name macOS, Linux and Windows; show the PowerShell install command and requirements; remove the limitation that the background server needs macOS or Linux.
- `CHANGELOG.md`: change. Name macOS, Linux and Windows in the release introduction and the install script line.
- `docs/tasks/README.md`: change. Add this card to the index.

## Behaviour

- Public docs name Windows only after the release check and the clean-account install of the release build have passed.
- Install commands are shown for each system, and the Windows program name is `ez.exe`.
- No page says Windows is planned for v1.0 after this change.

## Dependencies

- EZ-036, EZ-037, EZ-038, EZ-039.
- The full Windows release check and install on a clean account.

## Acceptance

- [ ] The full release check passes on the Windows release build.
- [ ] A clean Windows account installs the release with the documented command and finds `ez` on the path in a new window.
- [ ] `node scripts/check-repo.mjs` and the site checks pass.

## Out of scope

- Windows ARM builds.
- Signing the Windows program.
