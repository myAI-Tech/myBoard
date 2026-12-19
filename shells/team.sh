# Sourced by the setup and install scripts: finds your Apple signing team and exports it as
# MYBOARD_TEAM. Both project.yml files read it (`DEVELOPMENT_TEAM: ${MYBOARD_TEAM}`), so a
# regenerated Xcode project keeps your team, and no Team ID is ever written into the repo.
#
# Where it looks, in order: MYBOARD_TEAM already set; shells/.team (remembered, gitignored);
# the team you picked in either Xcode project. Whatever it finds is remembered in shells/.team.
SHELLS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TEAM_FILE="$SHELLS/.team"

team_in_project() { # the first DEVELOPMENT_TEAM set in an Xcode project, if any
  [ -f "$1/project.pbxproj" ] && grep -o 'DEVELOPMENT_TEAM = [A-Z0-9]\{10\}' "$1/project.pbxproj" | head -1 | awk '{print $3}'
}

if [ -z "${MYBOARD_TEAM:-}" ]; then
  for f in "$TEAM_FILE" "$SHELLS/macos/.team"; do
    [ -z "${MYBOARD_TEAM:-}" ] && [ -f "$f" ] && MYBOARD_TEAM="$(tr -d '[:space:]' < "$f")"
  done
fi
[ -z "${MYBOARD_TEAM:-}" ] && MYBOARD_TEAM="$(team_in_project "$SHELLS/ios/myBoard.xcodeproj" || true)"
[ -z "${MYBOARD_TEAM:-}" ] && MYBOARD_TEAM="$(team_in_project "$SHELLS/macos/myBoardMac.xcodeproj" || true)"
[ -n "${MYBOARD_TEAM:-}" ] && echo "$MYBOARD_TEAM" > "$TEAM_FILE"
export MYBOARD_TEAM="${MYBOARD_TEAM:-}"
