#!/usr/bin/env python3
"""Writes what the linker has to know about macOS: which library each function lives in.

    scripts/stub_sdk.py <folder> scripts/mac-symbols.txt

One small text file for each library, in the format of Apple's own ("tbd"). There is no code in them.
"""
import collections
import os
import sys

LIBS = {"libSystem": "/usr/lib/libSystem.B.dylib", "libobjc": "/usr/lib/libobjc.A.dylib", "libiconv": "/usr/lib/libiconv.2.dylib"}


def write(path, install, symbols):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    names = ", ".join(f"'{s}'" for s in sorted(symbols)) or "'_brightwork_none'"
    with open(path, "w") as f:
        f.write(f"--- !tapi-tbd\ntbd-version: 4\ntargets: [ arm64-macos ]\ninstall-name: '{install}'\nexports:\n  - targets: [ arm64-macos ]\n    symbols: [ {names} ]\n...\n")


def main(sdk, table):
    libs = collections.defaultdict(list)
    for line in open(table):
        words = line.split("#")[0].split()
        if len(words) == 2:
            libs[words[1]].append(words[0])
        elif words:
            libs[words[0]]  # a library that is linked, but used only through Objective-C
    for lib, symbols in libs.items():
        if lib in LIBS:
            for name in ("libSystem", "libc", "libm") if lib == "libSystem" else (lib,):
                write(f"{sdk}/usr/lib/{name}.tbd", LIBS[lib], symbols)
        else:
            version = "C" if lib in ("Foundation", "AppKit") else "A"
            write(f"{sdk}/System/Library/Frameworks/{lib}.framework/{lib}.tbd", f"/System/Library/Frameworks/{lib}.framework/Versions/{version}/{lib}", symbols)


if __name__ == "__main__":
    main(*sys.argv[1:])
