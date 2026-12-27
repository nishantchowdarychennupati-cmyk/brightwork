#!/bin/bash
# The linker that comes with Rust, as cargo calls it from scripts/build-on-linux.sh to make Mac programs. The two versions are ours: the app
# runs on macOS 13 and later, and behaves like one that was built for macOS 15.
args=()
while [ $# -gt 0 ]; do
  if [ "$1" = -platform_version ]; then
    args+=(-platform_version macos 13.0 15.0)
    shift 4
  else
    args+=("$1")
    shift
  fi
done
exec "$RUST_LLD" "${args[@]}" -fixup_chains ${LD64_EXTRA:-}
