#!/bin/bash
# Builds Brightwork.app on this Mac and puts it in ~/Applications.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || { echo "Run this on your Mac."; exit 1; }
[ -d node_modules ] || npm install
arch=$(uname -m); [ "$arch" = x86_64 ] && arch=x64
npx electron-packager . Brightwork --platform=darwin --arch="$arch" --app-bundle-id=local.brightwork \
  --icon=assets/icon.icns --out=dist --overwrite --prune=true --ignore='^/(dist|test|scripts|node_modules)($|/)'
app="dist/Brightwork-darwin-$arch/Brightwork.app"
codesign --force --deep --sign - "$app"
mkdir -p "$HOME/Applications"
rm -rf "$HOME/Applications/Brightwork.app"
ditto "$app" "$HOME/Applications/Brightwork.app"
open "$HOME/Applications/Brightwork.app"
echo "Installed in ~/Applications."
