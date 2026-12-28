#!/usr/bin/env bash
# Builds the files of a release on a Mac.
#   scripts/release.sh          for a release: signed and notarized, from a clean checkout with a changelog section
#   scripts/release.sh --test   the same files without those conditions, for testing only
# docs/releasing.md says what it needs.
set -euo pipefail
cd "$(dirname "$0")/.."

NOTARY_PROFILE=ezcode
PLATFORMS="
macos-aarch64 aarch64-apple-darwin build
macos-x86_64 x86_64-apple-darwin build
linux-aarch64 aarch64-unknown-linux-musl zigbuild
linux-x86_64 x86_64-unknown-linux-musl zigbuild
"

fail() { echo "release: $*" >&2; exit 1; }

# The notices of ported code, then those of every library in the program.
third_party() {
  cat docs/third-party.md
  echo
  node scripts/notices.mjs ez
}

case "${1:-}" in
  "") testing=false ;;
  --test) testing=true ;;
  *) fail "unknown option $1" ;;
esac
case "$(uname -s)" in
  Darwin) ;;
  MINGW* | MSYS* | CYGWIN*)
    version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/ez/Cargo.toml)"
    if ! $testing; then
      [ -z "$(git status --porcelain)" ] || fail "the checkout has uncommitted changes"
      node scripts/release-notes.mjs "v$version" >/dev/null
    fi
    target="${CARGO_TARGET_DIR:-$PWD/target}"
    files="$target/release-files"
    work="$target/release-work"
    trap 'rm -rf "$work"' EXIT
    rm -rf "$files" "$work"
    mkdir -p "$files" "$work"
    win_pwd="$(cygpath -m "$PWD" 2>/dev/null || echo "$PWD")"
    win_home="$(cygpath -m "$HOME" 2>/dev/null || echo "$HOME")"
    export RUSTFLAGS="--remap-path-prefix=$win_pwd=/ez --remap-path-prefix=$win_home=/build"
    cargo build --release --locked --package ez </dev/null
    folder="$work/windows-x86_64"
    mkdir "$folder"
    cp "$target/release/ez.exe" LICENSE "$folder/"
    third_party >"$folder/third-party.md"
    if LC_ALL=C grep -qaF "$win_home" "$folder/ez.exe"; then fail "windows-x86_64 holds the path of your home folder"; fi
    answer="$("$folder/ez.exe" --version </dev/null)"
    [ "$answer" = "ez $version" ] || fail "windows-x86_64 says \`$answer\` instead of \`ez $version\`"
    (cd "$folder" && tar -czf "$(cygpath -u "$files")/ez-windows-x86_64.tar.gz" ez.exe LICENSE third-party.md)
    (cd "$files" && sha256sum ez-windows-x86_64.tar.gz | sed 's/ \*/  /' >SHA256SUMS && cat SHA256SUMS)
    echo "ez $version: $files"
    if $testing; then echo "For testing only: the Windows program is not signed with a certificate."; fi
    exit 0
    ;;
  *) fail "this script needs a Mac or Windows" ;;
esac

version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/ez/Cargo.toml)"
identity="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)"
if ! $testing; then
  [ -z "$(git status --porcelain)" ] || fail "the checkout has uncommitted changes"
  node scripts/release-notes.mjs "v$version" >/dev/null
  [ -n "$identity" ] || fail "the keychain has no Developer ID Application certificate"
fi

target="${CARGO_TARGET_DIR:-$PWD/target}"
files="$target/release-files"
# Not the system's temporary folder, since Docker may not see it.
work="$target/release-work"
trap 'rm -rf "$work"' EXIT
rm -rf "$files" "$work"
mkdir -p "$files" "$work"

# Panic messages hold source paths. These keep the folders of the person who builds out of the program.
export RUSTFLAGS="--remap-path-prefix=$PWD=/ez --remap-path-prefix=$HOME=/build"
export CFLAGS="-ffile-prefix-map=$PWD=/ez -ffile-prefix-map=$HOME=/build"
export MACOSX_DEPLOYMENT_TARGET=11.0

# Signs a macOS program and has Apple check it.
sign() {
  codesign --force --options runtime --timestamp --sign "$identity" "$1"
  ditto -c -k "$1" "$work/notarize.zip"
  xcrun notarytool submit "$work/notarize.zip" --keychain-profile "$NOTARY_PROFILE" --wait | tee "$work/notary.log"
  grep -q "status: Accepted" "$work/notary.log" || fail "Apple did not accept $1"
}

# Prints what the program answers to --version, or nothing when this computer cannot start it.
said() {
  case "$1" in
    macos-*) "$2/ez" --version 2>/dev/null || true ;;
    linux-aarch64) docker run --rm --platform linux/arm64 -v "$2:/ez:ro" alpine /ez/ez --version 2>/dev/null || true ;;
    linux-x86_64) docker run --rm --platform linux/amd64 -v "$2:/ez:ro" alpine /ez/ez --version 2>/dev/null || true ;;
  esac
}

third_party >"$work/third-party.md"

not_started=""
while read -r name triple build; do
  [ -n "$name" ] || continue
  echo "== $name"
  cargo "$build" --release --locked --package ez --target "$triple" </dev/null
  folder="$work/$name"
  mkdir "$folder"
  cp "$target/$triple/release/ez" LICENSE "$work/third-party.md" "$folder/"

  if LC_ALL=C grep -qaF "$HOME" "$folder/ez"; then fail "$name holds the path of your home folder"; fi
  case "$name" in
    macos-*) if ! $testing; then sign "$folder/ez"; fi ;;
    linux-*) file "$folder/ez" | grep -Eq "static(ally|-pie) linked" || fail "$name is not static" ;;
  esac
  answer="$(said "$name" "$folder" </dev/null)"
  if [ -z "$answer" ]; then
    not_started="$not_started $name"
  elif [ "$answer" != "ez $version" ]; then
    fail "$name says \`$answer\` instead of \`ez $version\`"
  fi
  tar --no-xattrs --no-mac-metadata --uid 0 --gid 0 --uname "" --gname "" \
    -czf "$files/ez-$name.tar.gz" -C "$folder" ez LICENSE third-party.md
done <<<"$PLATFORMS"

(cd "$files" && shasum -a 256 ez-*.tar.gz >SHA256SUMS && cat SHA256SUMS)
echo "ez $version: $files"
[ -z "$not_started" ] || echo "Not started on this computer, so test them elsewhere:$not_started"
if $testing; then echo "For testing only: the macOS programs are not signed by a developer."; fi
