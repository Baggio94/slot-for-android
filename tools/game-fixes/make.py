#!/usr/bin/env python3
"""Writes crates/slot-android/src/game_fixes/lists.rs: the CRC32s of the
games that slot. plays with a known fix (game_fixes.rs says which).

The titles below come from published tests, each list naming its source.
Every No-Intro dump of a listed title is taken (regions, revisions,
re-releases), from libretro-database's DATs:

    python3 tools/game-fixes/make.py            # downloads the DATs
    python3 tools/game-fixes/make.py DAT_DIR    # or reads them there
"""
import re
import sys
import urllib.parse
import urllib.request
from pathlib import Path

DATS = "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/no-intro/"
SNES = "Nintendo - Super Nintendo Entertainment System"
MD = "Sega - Mega Drive - Genesis"
N64 = "Nintendo - Nintendo 64"

# N64 games whose frame rate rises with a faster CPU (Emulation General
# Wiki, Overclocking: Mupen64Plus's VI Refresh and 1964's overclock). Off
# by default: the handheld must have the power. Known by the cart header's
# media and game code (its first three serial letters), every region.
N64_TITLES = [
    r"^Bug's Life, A \(", r"^Aidyn Chronicles", r"^Armorines", r"^Big Mountain 2000",
    r"^Carmageddon 64", r"^Conker's Bad Fur Day", r"^Destruction Derby 64",
    r"^Donald Duck - (Goin' Quackers|Quack Attack)", r"^Duck Dodgers", r"^Daffy Duck Starring as Duck Dodgers", r"^Earthworm Jim 3D",
    r"^Extreme-G \(", r"^Extreme-G XG2", r"^F1 Racing Championship", r"^F1 Pole Position 64",
    r"^Gex 3 - Deep Cover Gecko", r"^GoldenEye 007", r"^Hot Wheels - Turbo Racing",
    r"^Human Grand Prix - The New Generation", r"^Jet Force Gemini", r"^Star Twins",
    r"^Jeremy McGrath Supercross 2000", r"^Kobe Bryant in NBA Courtside", r"^Madden Football 64",
    r"^Madden NFL (99|2000|2001|2002)", r"^Milo's Astro Lanes", r"^Monaco Grand Prix", r"^Racing Simulation 2",
    r"^Monster Truck Madness 64", r"^NASCAR (99|2000)", r"^NBA in the Zone '98", r"^NBA Pro 98",
    r"^Off Road Challenge", r"^Perfect Dark \(", r"^Quake II \(", r"^Rakugakids", r"^Rayman 2",
    r"^Roadsters", r"^StarCraft 64", r"^Starshot - Space Circus Fever", r"^Super Robot Spirits",
    r"^Taz Express", r"^New Tetris, The", r"^Tom Clancy's Rainbow Six", r"^Tonic Trouble",
    r"^Toy Story 2", r"^Transformers - Beast Wars Transmetals", r"^Turok 2 - Seeds of Evil",
    r"^Violence Killer - Turok New Generation", r"^V-Rally Edition 99", r"^WCW vs. nWo - World Tour",
    r"^World Cup 98", r"^South Park Rally",
    # Multiplayer races only (several screens at once).
    r"^Mario Kart 64", r"^San Francisco Rush",
]

# Each list: (Rust name, DAT, what it fixes, title patterns).
LISTS = [
    # MiSTer SNES Turbo tests, rank A: the slowdown gone, nothing else
    # changed (gatecat/SNES_MiSTer_ulx3s, SNES_Turbo.md). Ranma 1/2 left
    # out: the page doesn't say which of the six. Contra III is rank E
    # (won't start): never listed.
    ("SNES_CPU", SNES, "SNES games whose slowdown a faster CPU removes", [
        r"^GunForce \(", r"^Mega Man X \(", r"^Rockman X \(", r"^Parodius Da!",
        r"^Phalanx", r"^Super Bomberman 3 \(", r"^Super R-Type \(",
        r"^Super Star Wars \(", r"^Thunder Spirits \(", r"^U\.N\. Squadron \(",
        r"^Area 88 \(", r"^Gradius III \(",
    ]),
    # The same page and libretro's forum ("Overclocked SFX Snes games"):
    # the Super FX games that draw more frames with a faster chip.
    ("SNES_SUPERFX", SNES, "Super FX games that draw more frames with a faster chip", [
        r"^Star Fox \(", r"^Star Fox 2 \(", r"^Starwing", r"^Super Star Fox Weekend",
        r"^Stunt Race FX \(", r"^Wild Trax \(",
    ]),
    # Snes9x's own compatibility list: games it gets wrong that bsnes plays
    # right (docs.libretro.com/library/snes9x).
    ("SNES_BSNES", SNES, "SNES games Snes9x gets wrong and bsnes plays right", [
        r"^A\.S\.P\. - Air Strike Patrol", r"^Desert Fighter", r"^Secret of Evermore \((Europe|France|Germany|Spain)",
        r"^Doom \(", r"^Mecarobot Golf", r"^Hayazashi Nidan Morita Shougi 2",
    ]),
    # Mega Drives overclocked to 10-12 MHz by their owners (Game
    # Pilgrimage, "Mega Drive/Genesis - Overclock compatibility list"):
    # the games whose slowdown goes. Left out: those it breaks or speeds up
    # (Sparkster, The Punisher, Fantasia, Hyperstone Heist, Super Hang-On,
    # Winter Challenge, Vectorman, Batman & Robin, Sonic 2's bonus stages)
    # and those that only run faster (Air Diver, Lotus I and II).
    ("MD_CPU", MD, "Mega Drive games whose slowdown a faster 68000 removes", [
        r"^Alien Soldier \(", r"^Arrow Flash \(", r"^Bio Hazard Battle \(", r"^Crying - Aseimei Sensou",
        r"^Comix Zone \(", r"^Cyber-Cop \(", r"^Darius II \(", r"^Sagaia \(",
        r"^Double Dragon II - The Revenge", r"^Eliminate Down \(", r"^F-15 Strike Eagle II \(",
        r"^F-22 Interceptor", r"^Gaiares \(", r"^Grind Stormer \(", r"^V-V \(",
        r"^Gunstar Heroes \(", r"^Hit the Ice", r"^Mega Man - The Wily Wars \(",
        r"^Mortal Kombat 3 \(", r"^Ultimate Mortal Kombat 3 \(", r"^OutRun \(",
        r"^Panorama Cotton \(", r"^Psycho Pinball \(", r"^Road Rash \(", r"^Road Rash II \(",
        r"^Road Rash 3 \(", r"^Rocket Knight Adventures \(", r"^Samurai Shodown \(",
        r"^Samurai Spirits \(", r"^Sonic Spinball \(", r"^Sonic The Hedgehog \(",
        r"^Streets of Rage \(", r"^Revenge of Shinobi, The \(", r"^Thunder Force III \(",
        r"^Thunder Force IV \(", r"^Lightening Force", r"^Two Crude Dudes \(", r"^Crude Buster \(",
        r"^Uchuu Senkan Gomora \(", r"^Valis \(", r"^Viewpoint \(",
        r"^Wonder Boy III - Monster Lair", r"^WWF WrestleMania - The Arcade Game",
        r"^World of Illusion Starring", r"^I Love Mickey and Donald", r"^Zero Tolerance \(",
        # Regen's 68000 at 1.5x (Emulation General Wiki, Overclocking):
        # Rambo III's slowdown and Altered Beast's flicker gone.
        r"^Rambo III \(", r"^Altered Beast \(", r"^Juuouki \(",
    ]),
    # Duke Nukem 3D: right at 10 MHz, too fast at 12 (same list).
    ("MD_CPU_LIGHT", MD, "Mega Drive games that want only a little more 68000", [
        r"^Duke Nukem 3D \(",
    ]),
]


def dat_text(name: str, folder: Path | None) -> str:
    if folder is not None:
        return (folder / f"{name}.dat").read_text(encoding="utf-8", errors="replace")
    url = DATS + urllib.parse.quote(name) + ".dat"
    request = urllib.request.Request(url, headers={"User-Agent": "slot-android"})
    with urllib.request.urlopen(request) as answer:
        return answer.read().decode("utf-8", errors="replace")


def dumps(text: str):
    """(title, crc) of every game in a DAT, its first ROM's CRC."""
    for match in re.finditer(r'game \(\s*name "([^"]+)".*?rom \( name "[^"]+" size \d+ crc ([0-9A-Fa-f]{8})', text, re.S):
        yield match.group(1), int(match.group(2), 16)


def main() -> None:
    folder = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    texts: dict[str, list[tuple[str, int]]] = {}
    out = ["//! Generated by tools/game-fixes/make.py from libretro-database's",
           "//! No-Intro DATs: do not edit by hand. Sorted for binary search.", ""]
    for rust, dat, what, patterns in LISTS:
        games = texts.setdefault(dat, list(dumps(dat_text(dat, folder))))
        found = sorted({(crc, title) for title, crc in games
                        if not title.endswith((".md", ".sfc", ".smc"))
                        and any(re.search(p, title) for p in patterns)})
        missing = [p for p in patterns if not any(re.search(p, t) for t, _ in games)]
        if missing:
            sys.exit(f"{rust}: no dump for {missing}")
        out.append(f"/// {what}.")
        out.append(f"pub const {rust}: &[u32] = &[")
        for crc, title in found:
            out.append(f"    0x{crc:08X}, // {title}")
        out.append("];")
        out.append("")
    text = dat_text(N64, folder)
    serials = re.findall(r'game \(\s*name "([^"]+)".*?serial "([^"]+)"', text, re.S)
    missing = [p for p in N64_TITLES if not any(re.search(p, t) for t, _ in serials)]
    if missing:
        sys.exit(f"N64_CPU: no dump for {missing}")
    codes = {}
    for title, serial in serials:
        if any(re.search(p, title) for p in N64_TITLES) and len(serial) >= 3:
            codes.setdefault(serial[:3], title)
    # A code another known game also carries is left out (Donkey Kong 64's
    # NDO, Mario Party's NLB, Nightmare Creatures' NNC, a soccer game's
    # NWK): its game has another code, or is a LodgeNet or prototype dump.
    for title, serial in serials:
        known = not re.search(r"\((Proto|Audio|LodgeNet|Itch\.io)\)|\(World\)", title)
        if serial[:3] in codes and known and not any(re.search(p, title) for p in N64_TITLES):
            del codes[serial[:3]]
    out.append("/// N64 games whose frame rate rises with a faster CPU: the cart")
    out.append("/// header's media and game code (bytes 0x3B-0x3D).")
    out.append("pub const N64_CPU: &[&str] = &[")
    for code in sorted(codes):
        out.append(f'    "{code}", // {codes[code]}')
    out.append("];")
    out.append("")
    target = Path(__file__).resolve().parents[2] / "crates/slot-android/src/game_fixes/lists.rs"
    target.write_text("\n".join(out))
    print(f"wrote {target}")


if __name__ == "__main__":
    main()
