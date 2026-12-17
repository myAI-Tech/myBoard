#!/bin/bash
# Builds the Rust host (hosts/macos) and copies it into the app, next to the app's own
# executable. Xcode runs this after each build; it's quick when nothing changed.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"

# Homebrew installs rustup out of the way: use it first, then any cargo on the PATH.
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:$PATH"
# Xcode's SDK settings confuse cargo's own build scripts.
unset SDKROOT

PROFILE=release
cargo build --manifest-path "$ROOT/Cargo.toml" -p myboard-mac --$PROFILE
DEST="${TARGET_BUILD_DIR:-$HERE/build}/${EXECUTABLE_FOLDER_PATH:-myBoard.app/Contents/MacOS}"
mkdir -p "$DEST"
cp "$ROOT/target/$PROFILE/myboard-mac" "$DEST/myboard-mac"
# Sign it with the app's identity (if there is one), so macOS treats both as one app.
if [ -n "${EXPANDED_CODE_SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --sign "$EXPANDED_CODE_SIGN_IDENTITY" "$DEST/myboard-mac"
fi
