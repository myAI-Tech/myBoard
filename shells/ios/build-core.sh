#!/bin/bash
# Builds the Rust core for iOS and writes the Swift side of its API (UniFFI).
#
# Xcode runs this before every build (see project.yml), for the device or simulator being
# built. Run it yourself with `all` to build both:  ./shells/ios/build-core.sh all
#
# Output (never committed; see .gitignore):
#   Generated/myboard_ffi.swift        the Swift API: Keyboard, Link, Event, ...
#   Generated/include/                 the C header and module map Swift imports
#   Generated/lib/<platform>/libmyboard_ffi.a   the compiled core, linked into the app
set -euo pipefail

# Xcode starts scripts with a bare PATH: add the usual places cargo lives. rustup's own
# folders come first, so its cargo (which can build for iOS) wins over Homebrew's plain `rust`.
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
# Xcode's SDKROOT points at the iOS SDK, which breaks building the Mac-side bindings tool.
unset SDKROOT

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/shells/ios/Generated"
cd "$ROOT"

if ! command -v cargo >/dev/null; then
  echo "error: cargo not found. Install Rust with rustup (see shells/ios/README.md)." >&2
  exit 1
fi

# Which Rust targets to build: the platform Xcode is building, or both.
case "${1:-${PLATFORM_NAME:-all}}" in
  iphoneos)        PLATFORMS="iphoneos" ;;
  iphonesimulator) PLATFORMS="iphonesimulator" ;;
  *)               PLATFORMS="iphoneos iphonesimulator" ;;
esac

rust_target() {
  case "$1" in
    iphoneos) echo "aarch64-apple-ios" ;;
    # An Intel Mac's simulator is x86_64; Apple silicon's is arm64.
    iphonesimulator) if [ "$(uname -m)" = "x86_64" ]; then echo "x86_64-apple-ios"; else echo "aarch64-apple-ios-sim"; fi ;;
  esac
}

for platform in $PLATFORMS; do
  target="$(rust_target "$platform")"
  if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$target"; then
    rustup target add "$target"
  fi
  cargo build --release -p myboard-ffi --target "$target"
  mkdir -p "$OUT/lib/$platform"
  cp "target/$target/release/libmyboard_ffi.a" "$OUT/lib/$platform/"
done

# The Swift API, generated from the library just built. Files are replaced only when they
# change, so Xcode doesn't recompile the Swift side on every build.
first_target="$(rust_target "${PLATFORMS%% *}")"
TMP="$(mktemp -d)"
cargo run --quiet --release -p myboard-ffi --features cli --bin uniffi-bindgen -- \
  generate --library "target/$first_target/release/libmyboard_ffi.a" --language swift --out-dir "$TMP" --no-format
mkdir -p "$OUT/include"
mv "$TMP/myboard_ffiFFI.modulemap" "$TMP/module.modulemap"
for f in module.modulemap myboard_ffiFFI.h; do
  cmp -s "$TMP/$f" "$OUT/include/$f" || cp "$TMP/$f" "$OUT/include/$f"
done
cmp -s "$TMP/myboard_ffi.swift" "$OUT/myboard_ffi.swift" || cp "$TMP/myboard_ffi.swift" "$OUT/myboard_ffi.swift"
rm -rf "$TMP"
