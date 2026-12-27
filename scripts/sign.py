#!/usr/bin/env python3
"""Signs a Mac app for local use ("ad hoc"), the way `codesign --sign -` does, without a Mac.

    scripts/sign.py Brightwork.app local.brightwork
    scripts/sign.py --show <program>

The program inside must already carry a signature made by the linker, because this only replaces it. The format is
described in Apple's open-source `cs_blobs.h`; `scripts/sign_test.py` compares the result with one Apple's tool made.
"""
import hashlib, os, plistlib, struct, sys

PAGE = 4096
sha256 = lambda b: hashlib.sha256(b).digest()


def signature_place(b):
    """Where the signature lies in a 64-bit program: (command offset, offset, size), the end of the code, __LINKEDIT, __TEXT size."""
    magic, _, _, kind, n, _ = struct.unpack_from("<IIIIII", b, 0)
    assert magic == 0xFEEDFACF, "not a 64-bit program for one processor"
    at, sig, edit, text = 32, None, None, 0
    for _ in range(n):
        cmd, size = struct.unpack_from("<II", b, at)
        if cmd == 0x1D:  # LC_CODE_SIGNATURE
            sig = (at, *struct.unpack_from("<II", b, at + 8))
        elif cmd == 0x19:  # LC_SEGMENT_64
            name = b[at + 8 : at + 24].rstrip(b"\0")
            vmaddr, vmsize, off, filesize = struct.unpack_from("<QQQQ", b, at + 24)
            if name == b"__LINKEDIT":
                edit = (at, off, filesize)
            elif name == b"__TEXT":
                text = filesize
        at += size
    assert sig and edit, "the linker left no signature to replace"
    return sig, edit, text, kind == 2


def directory(code, ident, flags, special, text_size, main):
    """The list of hashes of all pages, with the hashes of the files around the program before it."""
    pages = [sha256(code[i : i + PAGE]) for i in range(0, len(code), PAGE)]
    ident = ident.encode() + b"\0"
    head = 88
    hashes = head + len(ident) + 32 * len(special)
    length = hashes + 32 * len(pages)
    fixed = struct.pack(">IIIIIIIIIBBBBIIIIQQQQ", 0xFADE0C02, length, 0x20400, flags, hashes, head, len(special), len(pages), len(code), 32, 2, 0, 12, 0, 0, 0, 0, 0, 0, text_size, 1 if main else 0)
    assert len(fixed) == head
    return fixed + ident + b"".join(reversed(special)) + b"".join(pages)


def superblob(cd):
    needs = struct.pack(">III", 0xFADE0C01, 12, 0)  # no requirements
    cms = struct.pack(">II", 0xFADE0B01, 8)  # no certificate
    blobs = [(0, cd), (2, needs), (0x10000, cms)]
    at = 12 + 8 * len(blobs)
    index, body = b"", b""
    for kind, b in blobs:
        index += struct.pack(">II", kind, at + len(body))
        body += b
    return struct.pack(">III", 0xFADE0CC0, at + len(body), len(blobs)) + index + body


NEEDS_HASH = sha256(struct.pack(">III", 0xFADE0C01, 12, 0))


def sign_program(path, ident, info=None, resources=None):
    b = bytearray(open(path, "rb").read())
    (cmd, off, _), (seg, seg_off, _), text, main = signature_place(b)
    special = [sha256(info) if info else bytes(32), NEEDS_HASH] + ([sha256(resources)] if resources else [])
    pages = (off + PAGE - 1) // PAGE
    # The size is part of the pages that get hashed, so it has to be known first.
    size = 12 + 24 + 88 + len(ident) + 1 + 32 * (len(special) + pages) + 12 + 8
    room = (size + 15) // 16 * 16
    struct.pack_into("<II", b, cmd + 8, off, room)
    filesize = off + room - seg_off
    struct.pack_into("<Q", b, seg + 48, filesize)
    struct.pack_into("<Q", b, seg + 32, (filesize + 16383) // 16384 * 16384)
    code = bytes(b[:off])
    blob = superblob(directory(code, ident, 0x2, special, text, main))
    assert len(blob) == size, (len(blob), size)
    mode = os.stat(path).st_mode
    # A new file, not a changed one: macOS remembers the signature of a file it has seen.
    with open(path + ".new", "wb") as f:
        f.write(code + blob + bytes(room - size))
    os.chmod(path + ".new", mode)
    os.replace(path + ".new", path)


RULES = {"^Resources/": True, "^Resources/.*\\.lproj/": {"optional": True, "weight": 1000.0}, "^Resources/.*\\.lproj/locversion.plist$": {"omit": True, "weight": 1100.0}, "^Resources/Base\\.lproj/": {"weight": 1010.0}, "^version.plist$": True}
RULES2 = {
    ".*\\.dSYM($|/)": {"weight": 11.0}, "^(.*/)?\\.DS_Store$": {"omit": True, "weight": 2000.0},
    "^(Frameworks|SharedFrameworks|PlugIns|Plug-ins|XPCServices|Helpers|MacOS|Library/(Automator|Spotlight|LoginItems))/": {"nested": True, "weight": 10.0},
    "^.*": True, "^Info\\.plist$": {"omit": True, "weight": 20.0}, "^PkgInfo$": {"omit": True, "weight": 20.0}, "^Resources/": {"weight": 20.0},
    "^Resources/.*\\.lproj/": {"optional": True, "weight": 1000.0}, "^Resources/.*\\.lproj/locversion.plist$": {"omit": True, "weight": 1100.0}, "^Resources/Base\\.lproj/": {"weight": 1010.0},
    "^[^/]+$": {"nested": True, "weight": 10.0}, "^embedded\\.provisionprofile$": {"weight": 20.0}, "^version\\.plist$": {"weight": 20.0},
}


def seal(contents):
    """The list of everything in Resources with its hashes. This app has no nested programs or translations."""
    files, files2 = {}, {}
    for d, _, names in os.walk(os.path.join(contents, "Resources")):
        for n in names:
            p = os.path.join(d, n)
            rel = os.path.relpath(p, contents)
            assert not os.path.islink(p) and ".lproj/" not in rel, rel
            data = open(p, "rb").read()
            files[rel] = hashlib.sha1(data).digest()
            files2[rel] = {"hash2": sha256(data)}
    return plistlib.dumps({"files": files, "files2": files2, "rules": RULES, "rules2": RULES2})


def sign_app(app, ident):
    contents = os.path.join(app, "Contents")
    info = open(os.path.join(contents, "Info.plist"), "rb").read()
    program = os.path.join(contents, "MacOS", plistlib.loads(info)["CFBundleExecutable"])
    resources = seal(contents)
    os.makedirs(os.path.join(contents, "_CodeSignature"), exist_ok=True)
    with open(os.path.join(contents, "_CodeSignature", "CodeResources"), "wb") as f:
        f.write(resources)
    sign_program(program, ident, info, resources)


def read(path):
    """The signature of a program, taken apart, with every page hash checked."""
    b = open(path, "rb").read()
    (_, off, size), _, text, main = signature_place(b)
    s = b[off : off + size]
    magic, length, n = struct.unpack_from(">III", s, 0)
    assert magic == 0xFADE0CC0, "no signature"
    out = {"size": size, "length": length, "blobs": []}
    for i in range(n):
        kind, at = struct.unpack_from(">II", s, 12 + 8 * i)
        m, l = struct.unpack_from(">II", s, at)
        blob = s[at : at + l]
        out["blobs"].append((kind, m, l, blob))
        if kind == 0:
            f = struct.unpack_from(">IIIIIIIIIBBBBIIIIQQQQ", blob, 0)
            keys = "magic length version flags hashes ident special pages limit hash_size hash_type platform page_bits spare scatter team spare3 limit64 text_base text_size text_flags".split()
            cd = dict(zip(keys, f))
            cd["name"] = blob[cd["ident"] :].split(b"\0")[0].decode()
            H, hs = cd["hashes"], cd["hash_size"]
            cd["special_hashes"] = [blob[H - hs * (j + 1) : H - hs * j] for j in range(cd["special"])]
            algo = {1: hashlib.sha1, 2: hashlib.sha256}[cd["hash_type"]]
            page = 1 << cd["page_bits"]
            cd["pages_ok"] = all(blob[H + hs * j : H + hs * (j + 1)] == algo(b[j * page : min((j + 1) * page, cd["limit"])]).digest() for j in range(cd["pages"]))
            out["cd"] = cd
    out["text"], out["main"], out["offset"], out["code"] = text, main, off, b[:off]
    return out


if __name__ == "__main__":
    if sys.argv[1] == "--show":
        r = read(sys.argv[2])
        cd = r["cd"]
        print({k: (v if not isinstance(v, bytes) else v.hex()) for k, v in cd.items() if k != "special_hashes"})
        print("special", [h.hex()[:16] for h in cd["special_hashes"]], "blobs", [(k, hex(m), l) for k, m, l, _ in r["blobs"]], "size", r["size"], "length", r["length"], "text", r["text"])
        sys.exit(0 if cd["pages_ok"] else 1)
    sign_app(sys.argv[1], sys.argv[2])
