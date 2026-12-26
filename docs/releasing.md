# Releasing

How a maintainer builds the files of a release on a Mac. `scripts/release.sh` makes one archive per system and a file with their digests:

| File | System |
|---|---|
| `ez-macos-aarch64.tar.gz` | macOS on Apple silicon |
| `ez-macos-x86_64.tar.gz` | macOS on Intel |
| `ez-linux-aarch64.tar.gz` | Linux on ARM |
| `ez-linux-x86_64.tar.gz` | Linux on Intel or AMD |
| `ez-windows-x86_64.tar.gz` | Windows on Intel or AMD |
| `SHA256SUMS` | The SHA-256 digest of each archive |

Each archive has the program at its top level, `ez` for macOS and Linux and `ez.exe` for Windows, with the license and the notices of third-party code. `ez update` looks for these names, so a change to them must also change `crates/ez/src/update.rs`.

## Set up the Mac

You do this once.

1. Install the build tools:

   ```
   rustup target add x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl
   brew install zig cargo-zigbuild
   ```

2. Create a Developer ID Application certificate in the Apple Developer account and add it to the keychain. macOS warns about a downloaded program that has no such signature.
3. Store the credentials for Apple's notary service under the name `ezcode`. The command asks for them:

   ```
   xcrun notarytool store-credentials ezcode
   ```

4. Optional: install Docker. The script then starts the Linux programs in a container to check them.

## Set up Windows

Install Git for Windows, Rust and Node. The Windows branch of `scripts/release.sh` builds `ez-windows-x86_64.tar.gz` with the Rust GNU toolchain and runs in Git Bash. The Windows program is not signed yet.

## Build

1. In a pull request, set the version in `crates/ez/Cargo.toml`. In `CHANGELOG.md`, give the changes under "Unreleased" a heading with that version, such as `## 0.1.0`.
2. After the merge, check out that commit on the Mac and run `scripts/release.sh`. On Windows, run it in Git Bash to build the Windows archive.
3. Keep the archives from both computers and write one `SHA256SUMS` with the digest of every archive.

The files are in `target/release-files`. The script stops if the checkout has uncommitted changes, the changelog has no section for the version, the certificate is missing, or Apple does not accept a program. It compares the version of each program with the release, and lists the programs that this Mac could not start. Start those on another computer before you publish.

To try the script without a certificate or a changelog section, run `scripts/release.sh --test`. Do not publish these files.

## Publish

Upload the files with the release notes as a draft, check the draft on GitHub, then publish it there:

```
node scripts/release-notes.mjs v0.1.0 > target/release-notes.md
gh release create v0.1.0 --draft --title v0.1.0 --notes-file target/release-notes.md target/release-files/*
```

`ez update` finds the release as soon as it is published.
