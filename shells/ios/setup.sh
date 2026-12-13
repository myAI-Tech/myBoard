#!/bin/bash
# One step from a fresh checkout to the iOS app open in Xcode:
#   ./shells/ios/setup.sh
# Checks the tools, builds the Rust core for iPhone and the Simulator, generates the Xcode
# project from project.yml, and opens it. Safe to run again at any time.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"

# Homebrew installs rustup out of the way (it clashes with its plain `rust`): use it first.
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:$PATH"

need() { command -v "$1" >/dev/null || { echo "Missing $1. $2" >&2; exit 1; }; }
need xcodebuild "Install Xcode from the App Store, open it once, then run: xcode-select --install"
need xcodegen   "Install it with: brew install xcodegen"
need rustup     "iOS builds need rustup (Homebrew's plain 'rust' can't add iOS targets): brew install rustup"

# A fresh rustup has no toolchain yet.
rustup show active-toolchain >/dev/null 2>&1 || rustup default stable

rustup target add aarch64-apple-ios aarch64-apple-ios-sim
"$HERE/build-core.sh" all
cd "$HERE"
xcodegen generate
open myBoard.xcodeproj
echo
echo "In Xcode: pick the myBoard scheme and your iPhone (or a Simulator), set your team under"
echo "Signing & Capabilities, and press Run. Start the Mac side with: cargo run -p myboard-mac"
