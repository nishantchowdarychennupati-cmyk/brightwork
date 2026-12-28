#!/bin/bash
# Installs Brightwork from the DMG like a person would and tries it. For the build machine: it runs on a Mac that is
# thrown away afterwards. It goes on after a problem and reports all of them at the end.
set -uo pipefail
cd "$(dirname "$0")/.."
out=$PWD/report
mkdir -p "$out/pictures"
problems=()
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }
must() { local what=$1; shift; if "$@"; then echo "ok: $what"; else echo "PROBLEM: $what"; problems+=("$what"); fi; }
click() { limit 90 swift tests/ui/click.swift "$1" "$2"; }
picture() { screencapture -x "$out/pictures/$1.png" || echo "no picture of $1"; }

killall TextEdit 2>/dev/null # left open by the engine's tests
must "the disk image opens" hdiutil attach -nobrowse -quiet -mountpoint /tmp/brightwork-dmg dist/Brightwork.dmg
ls -l /tmp/brightwork-dmg
rm -rf /Applications/Brightwork.app
must "the app can be copied" ditto /tmp/brightwork-dmg/Brightwork.app /Applications/Brightwork.app
hdiutil detach -quiet /tmp/brightwork-dmg
app=/Applications/Brightwork.app/Contents/MacOS/Brightwork
must "the signature is valid" codesign --verify --strict --verbose=2 /Applications/Brightwork.app
codesign -dv /Applications/Brightwork.app 2>&1
only_macos() { ! otool -L "$app" | tail -n +2 | grep -vE '^\s+(/usr/lib/|/System/Library/)'; }
must "it needs nothing that is not on every Mac" only_macos
echo "version $("$app" --version), $(du -sh /Applications/Brightwork.app | cut -f1) installed, $(du -h dist/Brightwork.dmg | cut -f1) to download" | tee "$out/size.txt"

echo "--- every scan on this Mac, removing nothing"
check() { limit 300 "$app" --check --online | tee "$out/check.txt"; }
must "every scan comes back and the self-test passes" check

echo "--- the first start, the way a person does it: from a browser, without any permission"
running() { pgrep -x Brightwork > /dev/null; }
xattr -r -w com.apple.quarantine "0083;$(printf '%x' "$(date +%s)");Safari;$(uuidgen)" /Applications/Brightwork.app
# In the background: "open" waits until somebody answers what macOS asks.
open /Applications/Brightwork.app &
sleep 8
picture first-1-blocked
running && echo "macOS did not block it" || echo "macOS blocked it, as expected"
click 512 385 # "Done"
sleep 2
killall Brightwork 2>/dev/null
sleep 1
# The line from the instructions.
must "the line from the instructions works" xattr -dr com.apple.quarantine /Applications/Brightwork.app
limit 20 open /Applications/Brightwork.app
sleep 10
picture first-2-welcome
must "it opens after that" running
limit 25 osascript -e 'tell application "System Events" to keystroke "," using command down'
sleep 4
picture first-3-settings
limit 25 osascript -e 'tell application "System Events" to keystroke "2" using command down'
sleep 1
limit 25 osascript -e 'tell application "Brightwork" to quit' || killall Brightwork
sleep 3

echo "--- the tour through the app, on a fake Mac"
cargo build -q --locked -p brightwork-engine --example serve
root=$(target/debug/examples/serve build)
tour() {
  BRIGHTWORK_ROOT=$root BRIGHTWORK_TOUR=$PWD/tests/ui/tour.js BRIGHTWORK_SHOTS=$out/pictures BRIGHTWORK_RUNNING=com.talk.chat limit 240 "$app" > "$out/tour.txt" 2>&1
  local code=$?
  cat "$out/tour.txt"
  return $code
}
must "the tour through every page" tour

echo "--- a normal start"
"$app" > "$out/app.txt" 2>&1 &
pid=$!
sleep 10
picture real-start
must "it runs" kill -0 $pid
must "a second start hands over to the first one" limit 10 "$app"
sleep 1
one() { [ "$(pgrep -x Brightwork | wc -l | tr -d ' ')" = 1 ]; }
must "there is only one of it" one
echo "open: $(ps -o rss=,%cpu= -p $pid) (memory in KB, processor in %)" | tee -a "$out/size.txt"
limit 25 osascript -e 'tell application "System Events" to tell process "Brightwork" to click button 1 of window 1' || echo "could not press the close button"
sleep 25
picture real-closed
must "it stays in the menu bar when its window closes" kill -0 $pid
echo "window closed: $(ps -o rss=,%cpu= -p $pid)" | tee -a "$out/size.txt"
limit 20 osascript -e 'tell application "Brightwork" to quit' || echo "it did not take the request to quit"
sleep 3
gone() { ! kill -0 $pid 2>/dev/null; }
must "it quits when asked" gone
kill $pid 2>/dev/null

echo "--- a checkup of this Mac, in the window"
echo '{"welcomed":true}' > ~/Library/Application\ Support/Brightwork/settings.json
open -n /Applications/Brightwork.app
sleep 8
picture real-1-start
click 736 475 # "Start checkup"
sleep 75
picture real-2-checkup
for page in 2 5 7; do
  limit 25 osascript -e "tell application \"System Events\" to keystroke \"$page\" using command down"
  sleep 4
  picture "real-page-$page"
done
limit 20 osascript -e 'tell application "Brightwork" to quit' || killall Brightwork
sleep 3

echo "--- a start at login, without a window"
"$app" --hidden >> "$out/app.txt" 2>&1 &
pid=$!
sleep 7
must "it runs without a window" kill -0 $pid
picture real-hidden
limit 10 "$app"
sleep 5
picture real-shown-again
kill $pid
cat "$out/app.txt"
# What "Allow access" does first, so that the list in System Settings does not show an older Brightwork as allowed.
must "it may ask for Full Disk Access anew" limit 10 tccutil reset SystemPolicyAllFiles local.brightwork
ls ~/Library/Logs/DiagnosticReports 2>/dev/null | grep -i brightwork && { echo "PROBLEM: it crashed"; problems+=("it crashed"); head -c 6000 ~/Library/Logs/DiagnosticReports/*rightwork* | head -150; }

if [ ${#problems[@]} -gt 0 ]; then
  printf 'PROBLEM: %s\n' "${problems[@]}" | tee "$out/problems.txt"
  exit 1
fi
echo "Everything works."
