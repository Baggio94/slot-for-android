#!/usr/bin/env python3
"""Pack FinalBurn Neo's own cheat files for the Neo Geo and arcade sets slot. knows.

    python3 tools/cheats/pack_fbneo.py <FBNeo-cheats checkout> crates/slot-android/cheats/fbneo.cht.z

FinalBurn Neo reads <system>/fbneo/cheats/<set>.ini and offers each cheat
as a core option; slot. writes the set's file there before the game starts.
A version with no file of its own has its original's, as FinalBurn Neo
does, and a file another includes is written out in it.

The out file: "slot-fbneo-cheats 2\\n", the index's length (4 bytes, little
endian), the index, then the games. Index and games are zlib streams of
UTF-8 lines; a game's versions share a stream, so one game is read without
the others:

    <offset> <length> <set>...      the index: a stream (its offset after
                                    the index) and the sets in it
    S <set>...                      a stream: sets that share an .ini,
    L <line>                        which follows, line by line

The cheats are finalburnneo/FBNeo-cheats' (pinned commit below), shipped
with their authors' permission (Siham, 2026-11-29).
"""
import os, re, struct, sys, zlib

COMMIT = "c72c882746580b38d8e93da27bbc41999024c08f"
ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../android/app/src/main/assets")


def sets():
    """Every set slot. knows -> its original, or itself."""
    out = {}
    with open(os.path.join(ASSETS, "neogeo-sets.tsv"), encoding="utf-8") as f:
        for name, parent, _ in (line.rstrip("\n").split("\t", 2) for line in f if line.strip()):
            out[name.strip()] = parent.strip() or name.strip()
    with open(os.path.join(ASSETS, "arcade-sets.tsv"), encoding="utf-8") as f:
        for row in (line.rstrip("\n").split("\t") for line in f if line.strip()):
            if row[2] != "bios":
                out[row[0]] = row[1] if row[2] == "clone" else row[0]
    return out


def read(folder, name, seen=()):
    """The lines of a set's file, what it includes written out in it, or None."""
    path = os.path.join(folder, name + ".ini")
    if name in seen or not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8", errors="replace") as f:
        text = f.read().replace("\r\n", "\n").replace("\r", "\n")
    out = []
    for line in text.split("\n"):
        other = re.match(r'include\s+"([^"]+)"', line)
        out += (read(folder, other[1], (*seen, name)) or []) if other else [line]
    while out and not out[-1].strip():
        out.pop()
    return out


def main():
    folder, out = os.path.join(sys.argv[1], "cheats"), sys.argv[2]
    families, own, cheats = {}, 0, 0
    for name, original in sorted(sets().items()):
        body = read(folder, name)
        own += body is not None
        body = body or read(folder, original)
        if body:
            families.setdefault(original, {}).setdefault(tuple(body), []).append(name)
            cheats += sum(1 for l in body if l.lstrip().startswith("cheat "))
    index, games, count = [], b"", 0
    for original, files in sorted(families.items()):
        lines = []
        for body, names in files.items():
            lines.append("S " + " ".join(names))
            lines += ["L " + l for l in body]
        data = zlib.compress(("\n".join(lines) + "\n").encode("utf-8"), 9)
        names = [n for group in files.values() for n in group]
        count += len(names)
        index.append(f"{len(games)} {len(data)} {' '.join(names)}")
        games += data
    head = zlib.compress(("\n".join(index) + "\n").encode("utf-8"), 9)
    with open(out, "wb") as f:
        f.write(b"slot-fbneo-cheats 2\n" + struct.pack("<I", len(head)) + head + games)
    print(f"{count} sets ({own} with a file of their own), {cheats} cheats, {os.path.getsize(out) // 1024} KB")


if __name__ == "__main__":
    main()
