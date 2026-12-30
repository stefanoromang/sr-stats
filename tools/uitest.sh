#!/bin/zsh
# UI check: opens every popup in every theme, saves screenshots to shots/ and prints the memory footprint.
# Needs Accessibility permission for the terminal (it posts mouse clicks). Usage: tools/uitest.sh
set -euo pipefail
cd "${0:A:h}/.."
TMP="${TMPDIR:-/tmp}/srstats-uitest"; mkdir -p "$TMP" shots
[[ -x "$TMP/click" ]] || swiftc -O tools/click.swift -o "$TMP/click"
APP="build.noindex/SR Stats.app/Contents/MacOS/sr-stats"
# The test changes the theme and modules: keep the user's settings and give them back at the end.
defaults export com.stefano.srstats "$TMP/prefs.plist" 2>/dev/null || rm -f "$TMP/prefs.plist"
key_escape() { osascript -e 'tell application "System Events" to key code 53'; }
peak() { local mx=0 v; for i in {1..12}; do v=$(footprint -p "$1" | awk '/phys_footprint:/ {print $2}'); (( v > mx )) && mx=$v; sleep 0.25; done; echo $mx; }
# Stop every running copy (the installed one included) and wait until it is gone, so only the build
# under test owns the menu bar. The installed copy is reopened at the end.
quit_all() { osascript -e 'tell application id "com.stefano.srstats" to quit' &>/dev/null; pkill -x sr-stats 2>/dev/null; for _ in {1..40}; do pgrep -x sr-stats >/dev/null || return 0; sleep 0.1; done; pkill -9 -x sr-stats 2>/dev/null; sleep 0.3; }
typeset -A themes; themes=(1 sr 2 dark 3 light)
for t in 1 2 3; do
  name=$themes[$t]
  quit_all
  defaults write com.stefano.srstats theme -int $t
  for m in cpu gpu ram disk net sensors bat bt clock; do defaults write com.stefano.srstats module.$m -int 1; done
  SRSTATS_LAYOUT="$TMP/layout.txt" MallocSpaceEfficient=1 "$APP" &>/dev/null &
  pid=$!; sleep 3
  sleep 3
  grep -v "^#" "$TMP/layout.txt" > "$TMP/chips.txt"
  screencapture -x -R "$(awk 'NR==1 {print $2-30}' "$TMP/chips.txt"),0,420,40" "shots/$name-menubar.png"
  while read -r mod x y; do
    "$TMP/click" "$x" "$y"; sleep 1.2
    screencapture -x -R "$((x - 160)),$((y + 12)),320,640" "shots/$name-${mod:l}.png"
    echo "$name ${mod:l}: peak $(peak $pid) MB"
    key_escape; sleep 0.6
  done < "$TMP/chips.txt"
  echo "$name idle after popups: $(peak $pid) MB"
done
kill $pid 2>/dev/null || true
if [[ -f "$TMP/prefs.plist" ]]; then defaults import com.stefano.srstats "$TMP/prefs.plist"; else defaults delete com.stefano.srstats 2>/dev/null || true; fi
# The test closed the installed copy: start it again.
quit_all
[[ -d "/Applications/SR Stats.app" ]] && open "/Applications/SR Stats.app"
