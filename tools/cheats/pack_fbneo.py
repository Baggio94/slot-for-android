#!/usr/bin/env python3
"""Pack FinalBurn Neo's own cheat files for the Neo Geo sets slot. knows.

    python3 tools/cheats/pack_fbneo.py <FBNeo-cheats checkout> <neogeo-sets.tsv> <out file>

FinalBurn Neo reads <system>/fbneo/cheats/<set>.ini and offers each cheat
as a core option; slot. writes the set's file there before the game starts.
The out file is a zlib stream of UTF-8 lines:

    slot-fbneo-cheats 1
    S <set>           a set's .ini follows, line by line
    L <line>

The cheats are finalburnneo/FBNeo-cheats' (pinned commit below), shipped
with their authors' permission (Siham, 2026-11-29); Neo Geo sets only.
"""
import os, sys, zlib

COMMIT = "c72c882746580b38d8e93da27bbc41999024c08f"


def main():
    repo, sets_tsv, out = sys.argv[1:4]
    with open(sets_tsv, encoding="utf-8") as f:
        sets = sorted({line.split("\t", 1)[0].strip() for line in f if line.strip()})
    lines = ["slot-fbneo-cheats 1"]
    packed = cheats = 0
    for name in sets:
        path = os.path.join(repo, "cheats", name + ".ini")
        if not os.path.isfile(path):
            continue
        with open(path, encoding="utf-8", errors="replace") as f:
            text = f.read().replace("\r\n", "\n").replace("\r", "\n")
        body = [l for l in text.split("\n")]
        while body and not body[-1].strip():
            body.pop()
        lines.append(f"S {name}")
        lines.extend(f"L {l}" for l in body)
        packed += 1
        cheats += sum(1 for l in body if l.lstrip().startswith("cheat "))
    data = zlib.compress(("\n".join(lines) + "\n").encode("utf-8"), 9)
    with open(out, "wb") as f:
        f.write(data)
    print(f"neogeo: {packed} sets, {cheats} cheats, {len(data) // 1024} KB")


if __name__ == "__main__":
    main()
