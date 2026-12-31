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

Each archive has the program at its top level, `ez` for macOS and Linux and `ez.exe` for Windows, with the license and the notices of third-party code: `docs/third-party.md`, then the libraries in the program, which `scripts/notices.mjs` reads from the lock file. `ez update` looks for these names, so a change to them must also change `crates/ez/src/update.rs`.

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

## The desktop app

`scripts/desktop.sh` makes `ezCODE.app` for the kind of Mac it runs on, in `target/desktop-files/ezcode-desktop-macos-aarch64.zip` or `ezcode-desktop-macos-x86_64.zip`. The app holds the `ez` that runs its sessions, and needs macOS 13 or later. Like the release, it is signed, checked by Apple and built from a clean checkout; `scripts/desktop.sh --test` makes one for testing without that.

There is no app for Linux or Windows yet.

## Publish

Upload the files with the release notes as a draft, check the draft on GitHub, then publish it there:

```
node scripts/release-notes.mjs v0.1.0 > target/release-notes.md
gh release create v0.1.0 --draft --title v0.1.0 --notes-file target/release-notes.md target/release-files/*
```

Publishing the draft creates the tag. The `release` workflow only runs manually (`workflow_dispatch`) and creates a draft, so pushing a tag will not create an empty release without archives.

`ez update` and the install scripts find the release as soon as it is published. The packages below come after it, because the AUR recipe downloads its files.

## Packages

`scripts/packages.mjs` makes the npm packages and the AUR recipe from the five archives and `SHA256SUMS`. It stops if an archive is missing or does not match its digest. Run it on macOS or Linux, in the commit of the release:

```
node scripts/packages.mjs target/release-files target/packages
```

### npm

Everything is published under the name `ezcode-cli`. Version `0.1.0` holds a small launcher. The program for each system is a version of its own, such as `0.1.0-linux-x64`, and npm installs only the one that fits.

1. Try it before you publish. With the packages of your computer's system:

   ```
   npm pack --pack-destination target/packages target/packages/npm/ezcode-cli target/packages/npm/linux-x64
   npm install --prefix target/packages/try target/packages/ezcode-cli-0.1.0.tgz ezcode-cli-linux-x64@file:target/packages/ezcode-cli-0.1.0-linux-x64.tgz
   target/packages/try/node_modules/.bin/ez --version
   ```

2. Sign in with `npm login`, to an account with two-factor authentication.
3. Run the `npm publish` commands that the script printed, in that order. The launcher comes last, so nobody can install it before the programs are there. Keep the `--tag` of the others: without it, `npm install -g ezcode-cli` would install the program of one system.

A version on npm cannot be replaced. A fault in a package needs a new release.

### AUR

`ezcode-bin` needs an AUR account with an SSH key, and a computer with Arch Linux:

```
git clone ssh://aur@aur.archlinux.org/ezcode-bin.git
cp target/packages/aur/PKGBUILD ezcode-bin/
cd ezcode-bin
makepkg --cleanbuild --syncdeps
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO
git commit -m "ezcode-bin 0.1.0"
git push origin HEAD:master
```

### Omarchy

Omarchy takes new packages as a pull request to [`omacom/omarchy-pkgs`](https://github.com/omacom/omarchy-pkgs), which its README describes. `bin/add-package ezcode-bin --source aur` imports the recipe from the AUR. With `"watch": { "github": "0xJ1nn/ezcode", "pattern": "v(?P<version>[0-9]+(?:\\.[0-9]+)*)" }` under `upstream` in its `.omarchy/package.json`, later releases arrive there on their own.
