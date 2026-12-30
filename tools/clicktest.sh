#!/bin/zsh
# Popup behaviour check: open, close by second click, reopen, switch, Escape, click elsewhere. 8 rounds.
# Needs Accessibility permission for the terminal (it posts clicks and keys).
set -uo pipefail
cd "${0:A:h}/.."
TMP="${TMPDIR:-/tmp}/srstats-uitest"; mkdir -p "$TMP"
[[ -x "$TMP/click" ]] || swiftc -O tools/click.swift -o "$TMP/click"
cat > "$TMP/wins.swift" <<'SW'
import CoreGraphics
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
print(list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 101 }.count)
SW
[[ -x "$TMP/wins" ]] || swiftc -O "$TMP/wins.swift" -o "$TMP/wins"
# Stop every running copy (the installed one included) and wait until it is gone, so only the build
# under test owns the menu bar. The installed copy is reopened at the end.
quit_all() { osascript -e 'tell application id "com.stefano.srstats" to quit' &>/dev/null; pkill -x sr-stats 2>/dev/null; for _ in {1..40}; do pgrep -x sr-stats >/dev/null || return 0; sleep 0.1; done; pkill -9 -x sr-stats 2>/dev/null; sleep 0.3; }
quit_all
SRSTATS_LAYOUT="$TMP/layout.txt" "build.noindex/SR Stats.app/Contents/MacOS/sr-stats" >/dev/null 2>"$TMP/app.log" &
pid=$!; sleep 4
read -r _ x y < "$TMP/layout.txt"; x2=$(sed -n 2p "$TMP/layout.txt" | awk '{print $2}')
pass=0; fail=0
check() { local got; sleep 0.5; got=$("$TMP/wins" $pid); echo "== $1 -> $got" >> "$TMP/app.log"; if [[ $got == "$2" ]]; then ((pass++)); else ((fail++)); echo "FAIL: $1 (got $got, want $2)"; fi; }
esc() { osascript -e 'tell application "System Events" to key code 53'; }
for r in {1..8}; do
  "$TMP/click" $x $y;   check "r$r open" 1
  "$TMP/click" $x $y;   check "r$r second click closes" 0
  "$TMP/click" $x $y;   check "r$r reopen" 1
  "$TMP/click" $x2 $y;  check "r$r switch chip" 1
  esc;                  check "r$r Escape closes" 0
  "$TMP/click" $x2 $y;  check "r$r open other" 1
  "$TMP/click" 700 600; check "r$r click elsewhere closes" 0
done
echo "click checks: $pass passed, $fail failed"
kill $pid
# The test closed the installed copy: start it again.
quit_all
[[ -d "/Applications/SR Stats.app" ]] && open "/Applications/SR Stats.app"
