# Releasing

How a maintainer builds the files of a release on a Mac. `scripts/release.sh` makes one archive per system and a file with their digests:

| File | System |
|---|---|
| `ez-macos-aarch64.tar.gz` | macOS on Apple silicon |
| `ez-macos-x86_64.tar.gz` | macOS on Intel |
| `ez-linux-aarch64.tar.gz` | Linux on ARM |
| `ez-linux-x86_64.tar.gz` | Linux on Intel or AMD |
| `SHA256SUMS` | The SHA-256 digest of each archive |

Each archive has the program `ez`, the license and the notices of third-party code at its top level. `ez update` looks for these names, so a change to them must also change `crates/ez/src/update.rs`.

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

## Build

1. In a pull request, set the version in `crates/ez/Cargo.toml`. In `CHANGELOG.md`, give the changes under "Unreleased" a heading with that version, such as `## 0.1.0`.
2. After the merge, check out that commit and run:

   ```
   scripts/release.sh
   ```

The files are in `target/release-files`. The script stops if the checkout has uncommitted changes, the changelog has no section for the version, the certificate is missing, or Apple does not accept a program. It compares the version of each program with the release, and lists the programs that this Mac could not start. Start those on another computer before you publish.

To try the script without a certificate or a changelog section, run `scripts/release.sh --test`. Do not publish these files.

## Publish

Upload the files with the release notes as a draft, check the draft on GitHub, then publish it there:

```
node scripts/release-notes.mjs v0.1.0 > target/release-notes.md
gh release create v0.1.0 --draft --title v0.1.0 --notes-file target/release-notes.md target/release-files/*
```

`ez update` finds the release as soon as it is published.

## Blood previews

The experimental Blood build in [`blood/`](../blood/README.md) ships separately from the stable Rust release. It follows the preview channel opencode uses for its native CLI: a separate tag prefix and prerelease flag, so the stable `v*` release and `ez update` stay on the Rust build.

- Tags are `blood-v<version>`, such as `blood-v0.1.0-preview.1`, marked prerelease and never latest.
- Archives are `ez-blood-macos-aarch64.tar.gz`, `ez-blood-macos-x86_64.tar.gz`, `ez-blood-linux-aarch64.tar.gz` and `ez-blood-linux-x86_64.tar.gz`, with `SHA256SUMS`. Each archive holds the `ez-blood` program, `LICENSE` and `third-party.md` at its top level.
- `blood/ez/version.blood` carries the version. Set it for the release commit, or let the workflow set it from the `version` input.

Run the `blood release` workflow from `main` with `publish` off first to build and keep the archives as workflow artifacts, then run it again with `publish: true` and the release notes to create the GitHub prerelease:

```sh
gh workflow run release-blood.yml --ref main -f version=0.1.0-preview.1
gh workflow run release-blood.yml --ref main -f version=0.1.0-preview.1 -f publish=true -F release_notes=notes.md
```

The workflow builds each target natively: macOS arm64 and Intel on a macOS arm64 runner (Intel is cross-compiled), Linux x86-64 and arm64 on their own runners. It installs Blood at the version pinned in `blood/workspace.blood` through `anomalyco/blood/.github/actions/setup-blood`.
