#!/usr/bin/env python3
"""Pack libretro-database's cheat files into slot.'s cheat packs.

    python3 tools/cheats/pack.py <libretro-database checkout> <out dir> [system...]

The checkout needs the folders cht/ and metadat/no-intro/ (pinned commit:
see COMMIT below). For each system it writes <out>/<system>.cht.z, a zlib
stream of UTF-8 lines:

    slot-cheats 1
    R <crc32> <file>[,<file>...]      ROM checksum (No-Intro) -> cheat files
    F <name>                          a cheat file (No-Intro style name)
    C <description>\t<code>           one of its cheats

RetroArch's memory cheats (handler 1, no code) become a code slot. applies
itself, "mem:<address>=<value>" (crates/slot-retro/src/memory_cheats.rs), and
so do the Neo Geo Pocket's: its cores apply none, and their addresses count
from the start of its RAM. Files ending in "(Rumbles)", memory cheats that
only test a value and codes with a value to choose ("??") on the Neo Geo
Pocket are left out, and on the Nintendo 64 those with a value to choose
("XXXX") and those that only wait for a button ("Activator 1 P1"): alone
they do nothing. Its few German names get English ones (n64-english.tsv).
The cheats are libretro-database's, CC BY-SA 4.0.
"""
import html, os, re, sys, zlib

COMMIT = "c4e17d41ec1bb744fb064f7cefeb61b878fc5d64"
SYSTEMS = {
    "gb": "Nintendo - Game Boy",
    "gbc": "Nintendo - Game Boy Color",
    "gba": "Nintendo - Game Boy Advance",
    "nes": "Nintendo - Nintendo Entertainment System",
    "snes": "Nintendo - Super Nintendo Entertainment System",
    "md": "Sega - Mega Drive - Genesis",
    "sms": "Sega - Master System - Mark III",
    "gg": "Sega - Game Gear",
    # One shelf, two consoles: both folders go into one pack.
    "ws": ("Bandai - WonderSwan", "Bandai - WonderSwan Color"),
    "ngp": ("SNK - Neo Geo Pocket", "SNK - Neo Geo Pocket Color"),
    # Handy and Beetle Lynx: RetroArch's memory cheats.
    "lynx": "Atari - Lynx",
    # PC Engine / TurboGrafx-16 for Beetle PCE Fast. No SuperGrafx: its
    # games always play on Beetle PCE, which applies no cheats.
    "pce": "NEC - PC Engine - TurboGrafx 16",
    # Sega 32X for PicoDrive (3.5.0).
    "32x": "Sega - 32X",
    # Nintendo 64 for Mupen64Plus-Next (3.6.0): No-Intro's checksums are
    # of the big-endian .z64 dump; slot. reads every N64 ROM in that order.
    "n64": "Nintendo - Nintendo 64",
}
# Tags naming the cheat device, after the game's own No-Intro name.
DEVICES = ("Action Replay", "Pro Action Replay", "Game Genie", "GameShark",
           "Code Breaker", "Xploder", "Game Genie 2", "diff")

LINE = re.compile(r'^\s*(cheat(\d+)_(\w+))\s*=\s*(.*?)\s*$')


def unquote(value):
    value = value.strip()
    if len(value) >= 2 and value[0] == '"' and value[-1] == '"':
        value = value[1:-1]
    return value


def memory_code(e):
    """A RetroArch memory cheat (handler 1) as slot.'s "mem:" code, or ""."""
    e = {key: value.strip('" ') for key, value in e.items()}
    kind = {"1": "", "2": ",inc", "3": ",dec"}.get(e.get("cheat_type", "1"))
    size = int(e.get("memory_search_size", "3"))
    if kind is None or not e.get("address") or size > 5:
        return ""
    code = f"mem:{int(e['address']):X}={int(e.get('value', '0')):X}"
    if size > 3:
        code += f",w{2 if size == 4 else 4}"
        if e.get("big_endian") == "true":
            code += ",be"
    elif size < 3:
        code += f",m{int(e.get('address_bit_position', '255')) & 0xff:X}"
    count = int(e.get("repeat_count", "1"))
    if count > 1:
        # RetroArch walks a repeated part of a byte bit by bit: none has one.
        if size < 3:
            return ""
        code += f",x{count}:{int(e.get('repeat_add_to_address', '1'))}:{int(e.get('repeat_add_to_value', '0'))}"
    return code + kind


def ram_code(code):
    """The Neo Geo Pocket's "0D08:05+..." as a "mem:" code, or ""."""
    parts = [p.strip().split(":") for p in code.split("+")]
    if any(len(p) != 2 or not re.fullmatch("[0-9A-Fa-f]{4}", p[0])
           or not re.fullmatch("[0-9A-Fa-f]{2}", p[1]) or int(p[0], 16) >= 0x4000 for p in parts):
        return ""
    return "mem:" + "+".join(f"{int(a, 16):X}={int(v, 16):X}" for a, v in parts)


def read_cht(path, ram=False):
    entries = {}
    with open(path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            m = LINE.match(raw)
            if not m:
                continue
            entries.setdefault(int(m.group(2)), {})[m.group(3)] = unquote(m.group(4))
    cheats = []
    for index in sorted(entries):
        e = entries[index]
        code = clean(e.get("code", ""))
        desc = name(e.get("desc", "")) or f"Cheat {index + 1}"
        if e.get("handler", "0") == "1":
            code = memory_code(e)
        elif ram:
            code = ram_code(code)
        if not code:
            continue
        cheats.append((desc, code))
    return cheats


def n64_cheats(cheats):
    """The N64 cheats that do something, their names in English."""
    names = os.path.join(os.path.dirname(os.path.abspath(__file__)), "n64-english.tsv")
    with open(names, encoding="utf-8") as f:
        english = dict(line.rstrip("\n").split("\t") for line in f)
    kept = []
    for desc, code in cheats:
        lines = [line.strip().upper() for line in re.split("[+;]", code) if line.strip()]
        # D0 to D3 only compare: the next line of the same cheat is what runs.
        if "X" in code.upper() or all(re.match("D[0-3]", line) for line in lines):
            continue
        kept.append((english.get(desc, desc), code))
    return kept


def name(text):
    """A cheat's name without the marks of the web page it was copied from
    ("&amp;", "<u>Must</u>")."""
    return clean(re.sub(r"</?[a-zA-Z][^<>]*>", "", html.unescape(text)))


def clean(text):
    return " ".join(text.replace("\t", " ").split())


FORBIDDEN = re.compile(r'[&*/:`<>?\\|"]')


def title(name):
    """The bare title, for a game whose region or revision has no file."""
    name = FORBIDDEN.sub("_", name)
    name = re.sub(r"\s*[\(\[][^\)\]]*[\)\]]", "", name)
    return re.sub(r"[^0-9a-z]+", " ", name.lower()).strip()


def strip_devices(stem):
    """The game's own name: the cheat device tags taken off the end."""
    while True:
        for tag in DEVICES:
            suffix = f" ({tag})"
            if stem.endswith(suffix):
                stem = stem[: -len(suffix)]
                break
        else:
            return stem


def read_dat(path):
    """(game name, [crc]) from a clrmamepro No-Intro DAT."""
    games, name, crcs = [], None, []
    game_re = re.compile(r'^\s*name "(.*)"\s*$')
    rom_re = re.compile(r'\bcrc ([0-9A-Fa-f]{8})\b')
    with open(path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            if raw.startswith("game ("):
                name, crcs = None, []
            elif name is None and (m := game_re.match(raw)):
                name = m.group(1)
            elif raw.lstrip().startswith("rom (") and (m := rom_re.search(raw)):
                crcs.append(m.group(1).lower())
            elif raw.startswith(")") and name:
                games.append((name, crcs))
                name = None
    return games


def pack(db, out, system, folders):
    if isinstance(folders, str):
        folders = (folders,)
    files = []
    for folder in folders:
        cht_dir = os.path.join(db, "cht", folder)
        for entry in sorted(os.listdir(cht_dir)):
            if not entry.endswith(".cht") or entry.endswith("(Rumbles).cht"):
                continue
            cheats = read_cht(os.path.join(cht_dir, entry), ram=system == "ngp")
            # Verified on KONKR: replace only the known broken US Air Zonk code.
            if system == "pce" and entry == "Air Zonk (USA).cht":
                cheats = [(desc, "1f1a82:01+1f1a81:02"
                           if desc == "Invincibility" and code == "1f1a82:00+1f1a81:01"
                           else code) for desc, code in cheats]
            if system == "n64":
                cheats = n64_cheats(cheats)
            if cheats:
                files.append((entry[:-4], cheats))
    by_game, by_title = {}, {}
    for i, (stem, _) in enumerate(files):
        by_game.setdefault(strip_devices(stem), []).append(i)
        by_title.setdefault(title(stem), []).append(i)
    lines = ["slot-cheats 1"]
    matched = set()
    games = [g for folder in folders
             for g in read_dat(os.path.join(db, "metadat", "no-intro", folder + ".dat"))]
    for name, crcs in games:
        # RetroArch's file names: the No-Intro name with & and the
        # characters a file name can't hold as "_".
        hits = by_game.get(FORBIDDEN.sub("_", name)) or by_title.get(title(name))
        if not hits:
            continue
        matched.update(hits)
        for crc in sorted(set(crcs)):
            lines.append(f"R {crc} {','.join(map(str, hits))}")
    for stem, cheats in files:
        lines.append(f"F {stem}")
        lines.extend(f"C {desc}\t{code}" for desc, code in cheats)
    data = zlib.compress(("\n".join(lines) + "\n").encode("utf-8"), 9)
    with open(os.path.join(out, f"{system}.cht.z"), "wb") as f:
        f.write(data)
    count = sum(len(c) for _, c in files)
    print(f"{system}: {len(files)} files, {count} cheats, {len(matched)} files by checksum, "
          f"{len(data) // 1024} KB")


def main():
    db, out = sys.argv[1], sys.argv[2]
    only = sys.argv[3:]
    os.makedirs(out, exist_ok=True)
    for system, folder in SYSTEMS.items():
        if not only or system in only:
            pack(db, out, system, folder)


if __name__ == "__main__":
    main()
