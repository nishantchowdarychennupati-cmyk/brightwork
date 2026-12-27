#!/bin/bash
# Puts the DMG and the report of this build on a branch of its own, without history.
#   scripts/publish.sh <branch>
set -euo pipefail
cd "$(dirname "$0")/.."
branch=$1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
dir=$(mktemp -d)
if [ "$branch" = downloads ]; then
  cp dist/Brightwork.dmg "$dir/"
  printf '# Brightwork %s\n\n**[Download Brightwork.dmg](https://github.com/%s/raw/downloads/Brightwork.dmg)**\n\nSHA-256: `%s`\n\nBuilt and tested on a Mac by GitHub, from version %s of the code. The folder "report" shows how.\n' \
    "$version" "$GITHUB_REPOSITORY" "$(shasum -a 256 dist/Brightwork.dmg | cut -d' ' -f1)" "$GITHUB_SHA" > "$dir/README.md"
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
