#!/bin/bash
# Builds the myBoard menu-bar app and installs it in /Applications, replacing the copy there.
# Run it after each update instead of `cargo run`:
#
#   ./shells/macos/install.sh
#
# The installed app is the real thing: the menu-bar icon, the app icon, Launchpad and Spotlight,
# and Start at login (which only works from /Applications). It quits the running copy (and any
# Terminal host) first, so only one host is ever advertising.
#
# Signing: the app is signed with your own team, so macOS keeps its Accessibility permission
# across updates. shells/team.sh finds the team (MYBOARD_TEAM, or the one you picked in Xcode)
# and remembers it in shells/.team (gitignored: a Team ID is never committed).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:$PATH"

need() { command -v "$1" >/dev/null || { echo "Missing $1. $2" >&2; exit 1; }; }
need xcodebuild "Install Xcode from the App Store, open it once, then run: xcode-select --install"
need xcodegen   "Install it with: brew install xcodegen"
need cargo      "Install Rust with: brew install rustup && rustup default stable"

PROJECT="$HERE/myBoardMac.xcodeproj"
APP_ID="org.myai.myboard.mac"
DEST="/Applications/myBoard.app"

# 1. The signing team: given, remembered, or the one set in Xcode.
source "$HERE/../team.sh"
TEAM="$MYBOARD_TEAM"
if [ -z "$TEAM" ]; then
  echo "No signing team yet. Either open the project once (./shells/macos/setup.sh), pick your" >&2
  echo "team under Signing & Capabilities, and run this again; or run:" >&2
  echo "  MYBOARD_TEAM=<your 10-character Team ID> ./shells/macos/install.sh" >&2
  exit 1
fi

# 2. Build. The project is generated fresh (it picks up new files); the team is passed here,
#    so nothing has to be set in Xcode again.
(cd "$HERE" && xcodegen generate --quiet)
BUILD="$HERE/build/install"
echo "Building myBoard (the Rust host too; the first build takes a few minutes)..."
xcodebuild -project "$PROJECT" -scheme myBoardMac -configuration Release -derivedDataPath "$BUILD" \
  DEVELOPMENT_TEAM="$TEAM" -allowProvisioningUpdates -quiet build
BUILT="$BUILD/Build/Products/Release/myBoard.app"

# 3. Quit the running app and any Terminal host, then swap in the new copy.
osascript -e "quit app id \"$APP_ID\"" 2>/dev/null || true
pkill -x myboard-mac 2>/dev/null || true
sleep 1
rm -rf "$DEST"
ditto "$BUILT" "$DEST"
# Only the copy in Applications should exist: drop the build's own, so Launchpad and Spotlight
# don't list a second myBoard.
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
"$LSREGISTER" -u "$BUILT" 2>/dev/null || true
rm -rf "$BUILT"

# 4. Start it.
open "$DEST"
echo
echo "Installed $DEST and started it: look for the keyboard icon in the menu bar."
echo "First time only: allow myBoard in System Settings > Privacy & Security > Accessibility."
