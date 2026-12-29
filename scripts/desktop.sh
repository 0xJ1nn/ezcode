#!/usr/bin/env bash
# Builds the desktop app on a Mac, for this kind of Mac: ezCODE.app with the ez that runs its sessions, in a zip.
#   scripts/desktop.sh          for a release: signed and notarized, from a clean checkout
#   scripts/desktop.sh --test   the same app without those conditions, for testing only
# docs/releasing.md says what it needs.
set -euo pipefail
cd "$(dirname "$0")/.."

NOTARY_PROFILE=ezcode

fail() { echo "desktop: $*" >&2; exit 1; }

case "${1:-}" in
  "") testing=false ;;
  --test) testing=true ;;
  *) fail "unknown option $1" ;;
esac
[ "$(uname -s)" = Darwin ] || fail "this script needs a Mac"

case "$(uname -m)" in
  arm64) name=macos-aarch64 ;;
  *) name=macos-x86_64 ;;
esac
version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/ezcode/Cargo.toml)"
identity=-
if ! $testing; then
  [ -z "$(git status --porcelain)" ] || fail "the checkout has uncommitted changes"
  identity="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)"
  [ -n "$identity" ] || fail "the keychain has no Developer ID Application certificate"
fi

target="${CARGO_TARGET_DIR:-$PWD/target}"
files="$target/desktop-files"
work="$target/desktop-work"
trap 'rm -rf "$work"' EXIT
rm -rf "$files" "$work"
mkdir -p "$files" "$work"

# Panic messages hold source paths. These keep the folders of the person who builds out of the programs.
export RUSTFLAGS="--remap-path-prefix=$PWD=/ez --remap-path-prefix=$HOME=/build"
export CFLAGS="-ffile-prefix-map=$PWD=/ez -ffile-prefix-map=$HOME=/build"
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release --locked --package ez --package ezcode --bin ez --bin ezcode-desktop

app="$work/ezCODE.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
sed "s/VERSION/$version/" crates/ezcode/macos/Info.plist >"$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
cp "$target/release/ez" "$target/release/ezcode-desktop" "$app/Contents/MacOS/"
cp LICENSE site/assets/fonts/*-OFL.txt "$app/Contents/Resources/licenses/"
{ cat docs/third-party.md; echo; node scripts/notices.mjs ez ezcode; } >"$app/Contents/Resources/licenses/third-party.md"
for program in ez ezcode-desktop; do
  if LC_ALL=C grep -qaF "$HOME" "$app/Contents/MacOS/$program"; then fail "$program holds the path of your home folder"; fi
done

icon="$work/icon.iconset"
mkdir "$icon"
for size in 16 32 128 256 512; do
  sips -z $size $size assets/icon-macos-1024.png --out "$icon/icon_${size}x$size.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) assets/icon-macos-1024.png --out "$icon/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$icon" -o "$app/Contents/Resources/icon.icns"

# From the inside out: the app's own signature covers the program beside it.
options=(--force --options runtime --sign "$identity")
if ! $testing; then options+=(--timestamp); fi
codesign "${options[@]}" --identifier com.ezcode.app.ez "$app/Contents/MacOS/ez"
codesign "${options[@]}" "$app"
codesign --verify --deep --strict "$app"

zip="$files/ezcode-desktop-$name.zip"
if ! $testing; then
  ditto -c -k --keepParent "$app" "$work/notarize.zip"
  xcrun notarytool submit "$work/notarize.zip" --keychain-profile "$NOTARY_PROFILE" --wait | tee "$work/notary.log"
  grep -q "status: Accepted" "$work/notary.log" || fail "Apple did not accept the app"
  xcrun stapler staple "$app"
fi
ditto -c -k --keepParent "$app" "$zip"
answer="$("$app/Contents/MacOS/ez" --version)"
echo "ezCODE $version with $answer: $zip"
if $testing; then echo "For testing only: the app is not signed by a developer."; fi
