---
id: EZ-037
title: Install and update ez on Windows
milestone: M1
crate: ez
status: done
size: M
depends_on: [EZ-031]
---

## Goal

Windows releases include a PowerShell install script and an archive with `ez.exe`. `ez update` downloads that archive, checks its SHA-256 digest and replaces the running program.

## Files

- `site/install.ps1`: create. Download `SHA256SUMS` and `ez-windows-<processor>.tar.gz`, compute the SHA-256 digest with .NET, unpack `ez.exe`, check its version and move it into `~/.local/bin` or `EZ_INSTALL_DIR`. Print how to add the folder to the user path.
- `scripts/release.sh`: change. Build the Windows archive from Windows, remap local paths, check the version and write `SHA256SUMS`.
- `crates/ez/src/update.rs`: change. Look for `ez.exe` in the Windows archive, unpack and check it with a path tar understands, read the digest with `certutil`, rename the running program aside before moving the new one in, and roll back if the move fails.
- `crates/ez/src/update_windows_tests.rs`: create. Test the digest, the replacement and verbatim path handling on Windows.
- `docs/releasing.md`: change. List the Windows archive and the Windows build steps.
- `docs/tasks/README.md`, `CHANGELOG.md`: change. Add this card to the index and record the user-visible change.

## Behaviour

- A Windows release has `ez-windows-x86_64.tar.gz` with `ez.exe`, `LICENSE` and `third-party.md`, and `SHA256SUMS`.
- `site/install.ps1` installs into `~/.local/bin` by default, honours `EZ_INSTALL_DIR`, refuses a missing or wrong digest and says how to put the folder on the user path.
- `ez update` on Windows accepts the Windows archive with a program named `ez.exe`, checks the download against the release digest, verifies the version and replaces the running program by renaming the old one first.
- macOS and Linux release files and updates are unchanged.

## Dependencies

- EZ-031.

## Acceptance

- [ ] `scripts/release.sh --test` on Windows writes `release-files/ez-windows-x86_64.tar.gz` and `SHA256SUMS`, and the archive contains `ez.exe` that prints the release version.
- [ ] `cargo test -p ez --all-features update::` passes on Windows, macOS and Linux.
- [ ] `site/install.ps1` parses without errors in PowerShell and its digest and archive handling match the release layout.

## Out of scope

- Signing the Windows program.
- A Windows ARM archive.
