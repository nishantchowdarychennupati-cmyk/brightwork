#!/bin/bash
# Builds dist/Brightwork-<arch>.dmg. On a Mac the app is signed for local use first.
set -euo pipefail
cd "$(dirname "$0")/.."
arch="${1:-$(uname -m)}"; [ "$arch" = x86_64 ] && arch=x64
[ -d node_modules ] || npm install
npx electron-packager . Brightwork --platform=darwin --arch="$arch" --app-bundle-id=local.brightwork \
  --icon=assets/icon.icns --out=dist --overwrite --prune=true --ignore='^/(dist|test|scripts|node_modules)($|/)'
src="dist/Brightwork-darwin-$arch"
stage="$(mktemp -d)"
cp -a "$src/Brightwork.app" "$stage/"
ln -s /Applications "$stage/Applications"
cp scripts/dmg-readme.txt "$stage/Read me first.txt"
chmod -R u+rwX,go+rX "$stage"
if [ "$(uname)" = Darwin ]; then
  codesign --force --deep --sign - "$stage/Brightwork.app"
  codesign --verify --deep --strict "$stage/Brightwork.app"
  hdiutil create -volname Brightwork -srcfolder "$stage" -ov -format UDZO "dist/Brightwork-$arch.dmg"
else
  genisoimage -quiet -D -V Brightwork -no-pad -R -apple -o "dist/Brightwork-$arch.dmg" "$stage"
fi
echo "dist/Brightwork-$arch.dmg"
