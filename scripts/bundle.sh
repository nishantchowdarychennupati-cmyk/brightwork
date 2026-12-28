#!/bin/bash
# Builds Brightwork.app and dist/Brightwork.dmg on a Mac.
#   scripts/bundle.sh
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked -p brightwork
bin="${CARGO_TARGET_DIR:-target}/release/brightwork"

rm -rf dist
app=dist/stage/Brightwork.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/Brightwork"
cp app/icons/icon.icns "$app/Contents/Resources/icon.icns"
cp docs/credits.md "$app/Contents/Resources/credits.md"
sed "s/@VERSION@/$version/" app/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# Signed for use on your own Mac. There is no paid Apple developer account behind this app.
codesign --force --sign - --identifier local.brightwork "$app"
codesign --verify --strict --verbose=2 "$app"

ln -s /Applications dist/stage/Applications
cp scripts/dmg-readme.txt "dist/stage/If macOS will not open it.txt"
hdiutil create -quiet -volname Brightwork -srcfolder dist/stage -ov -format ULFO dist/Brightwork.dmg
hdiutil verify -quiet dist/Brightwork.dmg
ditto -c -k --keepParent "$app" dist/Brightwork.zip
ls -lh dist/Brightwork.dmg "$app/Contents/MacOS/Brightwork"
