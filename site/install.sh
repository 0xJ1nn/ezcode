#!/bin/sh
# Installs the newest release of ez:
#   curl -fsSL https://get-ezcode.pages.dev/install.sh | sh
# It goes to ~/.local/bin, or to the folder in EZ_INSTALL_DIR. To update it later, run: ez update
set -eu

RELEASE=https://github.com/0xJ1nn/ezcode/releases/latest/download

fail() {
  echo "ez was not installed: $*" >&2
  exit 1
}

# In a function, so that a download that stops halfway runs nothing.
main() {
  command -v curl >/dev/null || fail "curl is missing"

  case "$(uname -s)" in
    Darwin) system=macos ;;
    Linux) system=linux ;;
    *) fail "there is no build for $(uname -s) yet" ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) processor=aarch64 ;;
    x86_64 | amd64) processor=x86_64 ;;
    *) fail "there is no build for the processor $(uname -m)" ;;
  esac
  # A terminal under Rosetta calls an Apple silicon Mac x86_64.
  if [ "$system" = macos ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
    processor=aarch64
  fi

  folder="${EZ_INSTALL_DIR:-$HOME/.local/bin}"
  mkdir -p "$folder" || fail "cannot make the folder $folder"
  # In the same folder, since only a move inside one disk replaces ez in a single step.
  work="$(mktemp -d "$folder/.ez-install.XXXXXX")" || fail "cannot write to $folder"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM

  archive="ez-$system-$processor.tar.gz"
  # GitHub answers 404 for the newest release while there is none.
  if [ "$(curl -sL -o /dev/null -w '%{http_code}' "$RELEASE/SHA256SUMS")" = 404 ]; then
    fail "there is no release yet. To build it from source, see https://get-ezcode.pages.dev/docs/#install"
  fi

  echo "Downloading $archive"
  for file in SHA256SUMS "$archive"; do
    curl -fsSL -o "$work/$file" "$RELEASE/$file" || fail "cannot download $file. See https://github.com/0xJ1nn/ezcode/releases"
  done

  wanted="$(awk -v name="$archive" '$2 == name { print $1 }' "$work/SHA256SUMS")"
  if command -v shasum >/dev/null; then
    digest="$(shasum -a 256 "$work/$archive")"
  elif command -v sha256sum >/dev/null; then
    digest="$(sha256sum "$work/$archive")"
  else
    fail "cannot check the download: neither shasum nor sha256sum is there"
  fi
  if [ -z "$wanted" ] || [ "${digest%% *}" != "$wanted" ]; then
    fail "the download does not match its SHA-256 digest"
  fi

  tar -xzf "$work/$archive" -C "$work" ez || fail "cannot unpack $archive"
  version="$("$work/ez" --version)" || fail "ez does not start on this system"
  mv -f "$work/ez" "$folder/ez"
  echo "Installed $version in $folder"

  case ":$PATH:" in
    *":$folder:"*) echo "Start it in a project with: ez" ;;
    *)
      echo "Your shell does not look for programs in $folder yet. Add this line to its profile, such as ~/.zshrc or ~/.bashrc, and open a new terminal:"
      echo "  export PATH=\"$folder:\$PATH\""
      ;;
  esac
}

main
