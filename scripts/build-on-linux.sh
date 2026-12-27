#!/bin/bash
# Builds dist/Brightwork.dmg for Macs with Apple silicon on Linux, without a Mac and without Apple's SDK.
#   apt install clang llvm genisoimage zip && rustup target add aarch64-apple-darwin && scripts/build-on-linux.sh
#
# The linker only has to know which system library a function lives in. scripts/mac-symbols.txt says so for every
# function this app uses. A Mac remains the better place to build (scripts/bundle.sh), because it can also try the
# result.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
LLVM=${LLVM:-$(find /usr/lib -maxdepth 1 -name 'llvm-*' | sort -V | tail -1)/bin}
export LLVM
RUST_LLD=$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/rust-lld
export RUST_LLD
[ -x "$LLVM/clang" ] && [ -x "$RUST_LLD" ] || { echo "Install clang, llvm and Rust (with rustup) first"; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

python3 scripts/stub_sdk.py "$work/sdk" scripts/mac-symbols.txt
export SDKROOT=$work/sdk
export CC_aarch64_apple_darwin=$LLVM/clang AR_aarch64_apple_darwin=$LLVM/llvm-ar
export CFLAGS_aarch64_apple_darwin="-target arm64-apple-macosx13.0"
# cargo looks at the name of the linker to know how to talk to it.
ln -s "${LINKER:-$repo/scripts/ld64.sh}" "$work/ld64.lld"
export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=$work/ld64.lld
export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-C linker-flavor=ld64.lld"
# The linker leaves out names nobody needs. A separate tool would change the program after it was signed. The two
# libraries are parts of others, which Apple's own linker files would say.
export CARGO_PROFILE_RELEASE_STRIP=none LD64_EXTRA="-S -x -framework ColorSync -framework CoreServices"
cargo build --release --locked --target aarch64-apple-darwin -p brightwork
bin=${CARGO_TARGET_DIR:-target}/aarch64-apple-darwin/release/brightwork

echo "It needs, and every Mac has:"
"$LLVM/llvm-otool" -L "$bin" | tail -n +2 | cut -d'(' -f1 | tee "$work/needs"
if grep -vE '^\s+(/usr/lib/|/System/Library/Frameworks/)' "$work/needs"; then
  echo "It needs something that is not on every Mac"
  exit 1
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=$work/disk/Brightwork.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
cp "$bin" "$app/Contents/MacOS/Brightwork"
cp app/icons/icon.icns docs/credits.md "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" app/Info.plist > "$app/Contents/Info.plist"
python3 scripts/sign.py "$app" local.brightwork
python3 scripts/sign.py --show "$app/Contents/MacOS/Brightwork" > /dev/null

ln -s /Applications "$work/disk/Applications"
cp scripts/dmg-readme.txt "$work/disk/If macOS will not open it.txt"
chmod -R u=rwX,go=rX "$work/disk"
rm -f dist/Brightwork.dmg
genisoimage -quiet -D -V Brightwork -no-pad -R -o dist/Brightwork.dmg "$work/disk"
# The same app once more, for a Mac that does not open the image.
rm -f dist/Brightwork.zip
(cd "$work/disk" && zip -q -r -X "$repo/dist/Brightwork.zip" Brightwork.app)
ls -l dist "$app/Contents/MacOS/Brightwork"
(cd dist && sha256sum Brightwork.dmg Brightwork.zip)
