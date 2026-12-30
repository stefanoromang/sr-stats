#!/bin/zsh
# Installs the last build to /Applications/SR Stats.app, adds it to the login items and launches it.
set -euo pipefail
cd "${0:A:h}"
SRC="build.noindex/SR Stats.app"
DST="/Applications/SR Stats.app"
[[ -d "$SRC" ]] || { echo "Run ./build.sh first"; exit 1; }
pkill -x sr-stats 2>/dev/null && sleep 0.5 || true
rm -rf "$DST"
cp -R "$SRC" "$DST"
osascript -e 'tell application "System Events" to if not (exists login item "SR Stats") then make login item at end with properties {path:"/Applications/SR Stats.app", hidden:false}' >/dev/null
open "$DST"
echo "Installed $DST and added it to the login items"
