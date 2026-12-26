---
id: EZ-034
title: Save keys in Windows Credential Manager
milestone: M1
crate: ez-core
status: done
size: M
depends_on: [EZ-031]
---

## Goal

Provider keys saved with `/login` on Windows are kept in Windows Credential Manager, read back after a restart, and removed when cleared. `ez doctor` reports the keychain only when it works.

## Files

- `crates/ez-sandbox/src/win_cred.rs`: create. Safe wrappers over the Windows generic credential API.
- `crates/ez-sandbox/src/lib.rs`: change. Export the Windows module.
- `crates/ez-sandbox/Cargo.toml`: change. Keep the unsafe-code exception for this crate as the workspace rules allow.
- `crates/ez-core/src/secrets.rs`: change. Read, write and delete provider keys in Windows Credential Manager on Windows, and test a round trip.
- `crates/ez/src/commands.rs`: change. Name Windows Credential Manager in `ez doctor`.
- `docs/tasks/README.md`: change. Add this card to the index.

## Behaviour

- Keys are generic credentials under `ezcode:<provider>`, stored for the local machine and the current user.
- A missing credential reads as no key; a failed read or write is a keychain error with the account name.
- Removing a missing credential succeeds.
- A key or account containing a newline is refused, as on macOS.
- `ez doctor` probes the store and says `Windows Credential Manager` when it answers.

## Dependencies

None.

## Acceptance

- [ ] `cargo xtask check` passes.
- [ ] `cargo test -p ez-core secrets` passes on Windows with a credential round trip.
- [ ] `ez doctor` shows the Windows Credential Manager row as OK on Windows.

## Out of scope

- Windows Hello prompts or enterprise roaming credentials.
- Migrating keys from files or environment variables.
