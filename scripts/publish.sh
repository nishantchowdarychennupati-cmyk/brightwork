#!/bin/bash
# Puts the DMG and the report of this build on a branch of its own, without history.
#   scripts/publish.sh <branch>
set -euo pipefail
cd "$(dirname "$0")/.."
branch=$1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
dir=$(mktemp -d)
if [ "$branch" = downloads ]; then
  cp dist/Brightwork.dmg dist/Brightwork.zip "$dir/"
  link=https://github.com/$GITHUB_REPOSITORY/raw/downloads
  sum() { shasum -a 256 "dist/$1" | cut -d' ' -f1; }
  cat > "$dir/README.md" <<END
# Brightwork $version

**[Download Brightwork.dmg]($link/Brightwork.dmg)** for Macs with Apple silicon and macOS 13 or later.
The same app is also there [as a ZIP]($link/Brightwork.zip).

## Install

1. If an older Brightwork is open, quit it.
2. Open the DMG and drag Brightwork onto the Applications folder.
3. Open Terminal, paste this line and press Return:

   \`\`\`bash
   xattr -dr com.apple.quarantine /Applications/Brightwork.app
   \`\`\`

4. Open Brightwork.

macOS blocks apps from the internet whose makers do not pay Apple for a developer account. The line lifts that block for
this app and nothing else.

## Where it comes from

Built and tested on a Mac by GitHub, from commit $GITHUB_SHA. The folder "report" shows the tests and pictures.

| File | SHA-256 |
| --- | --- |
| Brightwork.dmg | \`$(sum Brightwork.dmg)\` |
| Brightwork.zip | \`$(sum Brightwork.zip)\` |
END
fi
[ -d report ] && cp -R report "$dir/report"
# Screens of a Mac are large. Half the size is still sharp enough to look at.
find "$dir/report" -name '*.png' -exec sips -Z 1600 {} \; > /dev/null 2>&1 || true
cd "$dir"
git init -q -b "$branch"
git add -A
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" commit -qm "Brightwork $version"
git push -q --force "https://x-access-token:$GITHUB_TOKEN@github.com/$GITHUB_REPOSITORY.git" "$branch"
echo "pushed to $branch"
