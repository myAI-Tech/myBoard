#!/bin/bash
# One step from a fresh checkout to the Mac menu-bar app open in Xcode:
#   ./shells/macos/setup.sh
# Checks the tools, generates the Xcode project from project.yml, and opens it. Safe to run
# again at any time.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:$PATH"

need() { command -v "$1" >/dev/null || { echo "Missing $1. $2" >&2; exit 1; }; }
need xcodebuild "Install Xcode from the App Store, open it once, then run: xcode-select --install"
need xcodegen   "Install it with: brew install xcodegen"
need cargo      "Install Rust with: brew install rustup && rustup default stable"

source "$HERE/../team.sh" # your signing team, so the new project keeps it
cd "$HERE"
xcodegen generate
open myBoardMac.xcodeproj
echo
echo "In Xcode: pick the myBoardMac scheme, set your team under Signing & Capabilities, and"
echo "press Run. A keyboard icon appears in the menu bar."
