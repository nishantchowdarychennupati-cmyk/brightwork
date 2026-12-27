#!/bin/bash
# Installs Brightwork from the DMG like a person would and tries it. For the build machine: it runs on a Mac that is
# thrown away afterwards.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$PWD/report
mkdir -p "$out/pictures"
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }

hdiutil attach -nobrowse -quiet -mountpoint /tmp/brightwork-dmg dist/Brightwork.dmg
ls -l /tmp/brightwork-dmg
rm -rf /Applications/Brightwork.app
ditto /tmp/brightwork-dmg/Brightwork.app /Applications/Brightwork.app
hdiutil detach -quiet /tmp/brightwork-dmg
app=/Applications/Brightwork.app/Contents/MacOS/Brightwork
codesign --verify --strict --verbose=2 /Applications/Brightwork.app
codesign -dv /Applications/Brightwork.app 2>&1
# It must not need anything that is not on every Mac.
if otool -L "$app" | tail -n +2 | grep -vE '^\s+(/usr/lib/|/System/Library/)'; then echo "needs something else"; exit 1; fi
echo "version $("$app" --version), $(du -sh /Applications/Brightwork.app | cut -f1) installed, $(du -h dist/Brightwork.dmg | cut -f1) to download" | tee "$out/size.txt"

echo "--- every scan on this Mac, removing nothing"
limit 300 "$app" --check --online | tee "$out/check.txt"

echo "--- the tour through the app, on a fake Mac"
cargo build -q --locked -p brightwork-engine --example serve
root=$(target/debug/examples/serve build)
set +e
BRIGHTWORK_ROOT=$root BRIGHTWORK_TOUR=$PWD/tests/ui/tour.js BRIGHTWORK_SHOTS=$out/pictures BRIGHTWORK_RUNNING=com.talk.chat limit 240 "$app" > "$out/tour.txt" 2>&1
code=$?
set -e
cat "$out/tour.txt"
[ $code = 0 ] || { echo "the tour ended with $code"; exit 1; }

echo "--- a normal start"
"$app" > "$out/app.txt" 2>&1 &
pid=$!
sleep 9
screencapture -x "$out/pictures/real-start.png" || true
kill -0 $pid
# A second start hands over to the first one and ends at once.
limit 10 "$app"
kill -0 $pid
[ "$(pgrep -x Brightwork | wc -l | tr -d ' ')" = 1 ]
echo "open: $(ps -o rss=,%cpu= -p $pid) (memory in KB, processor in %)" | tee -a "$out/size.txt"
osascript -e 'tell application "System Events" to tell process "Brightwork" to click button 1 of window 1' || echo "could not press the close button"
sleep 20
echo "window closed: $(ps -o rss=,%cpu= -p $pid)" | tee -a "$out/size.txt"
kill -0 $pid
limit 20 osascript -e 'tell application "Brightwork" to quit' || kill $pid
sleep 3
if kill -0 $pid 2>/dev/null; then echo "it did not quit"; kill $pid; fi

echo "--- a start at login, without a window"
"$app" --hidden & pid=$!
sleep 6
kill -0 $pid
screencapture -x "$out/pictures/real-hidden.png" || true
limit 10 "$app"
sleep 4
screencapture -x "$out/pictures/real-shown-again.png" || true
kill $pid
cat "$out/app.txt"
