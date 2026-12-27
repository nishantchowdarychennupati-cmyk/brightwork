#!/usr/bin/env python3
"""Compares scripts/sign.py with signatures that Apple's own `codesign` made.

    scripts/sign_test.py <program signed with `codesign --sign -`> [<signed app>]
"""
import os, plistlib, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sign

r = sign.read(sys.argv[1])
cd = r["cd"]
assert cd["pages_ok"] and cd["flags"] == 2, "not an ad-hoc signature by codesign"
real = open(sys.argv[1], "rb").read()[r["offset"] : r["offset"] + r["length"]]
mine = sign.superblob(sign.directory(r["code"], cd["name"], cd["flags"], cd["special_hashes"], r["text"], r["main"]))
assert mine == real, "the signature differs from Apple's"
assert cd["special_hashes"][1] == sign.NEEDS_HASH
print(f"{len(real)} bytes of signature are identical to Apple's")

if len(sys.argv) > 2:
    contents = os.path.join(sys.argv[2], "Contents")
    info = open(os.path.join(contents, "Info.plist"), "rb").read()
    listed = open(os.path.join(contents, "_CodeSignature", "CodeResources"), "rb").read()
    s = sign.read(os.path.join(contents, "MacOS", plistlib.loads(info)["CFBundleExecutable"]))["cd"]
    print("Info.plist is hash 1:", sign.sha256(info) == s["special_hashes"][0], " CodeResources is hash 3:", sign.sha256(listed) == s["special_hashes"][2])
    theirs = plistlib.loads(listed)
    print("rules the same:", theirs["rules"] == sign.RULES, " rules2 the same:", theirs["rules2"] == sign.RULES2)
    for k in ("rules", "rules2"):
        ours = getattr(sign, k.upper())
        for x in sorted(set(theirs[k]) ^ set(ours)):
            print("  only in", "theirs" if x in theirs[k] else "ours", k, x, theirs[k].get(x, ours.get(x)))
        for x in set(theirs[k]) & set(ours):
            if theirs[k][x] != ours[x]:
                print("  differs", k, x, theirs[k][x], ours[x])
    f = sorted(theirs["files2"].items())[:3]
    print("an entry of theirs:", f)
