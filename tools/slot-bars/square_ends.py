#!/usr/bin/env python3
"""Square ends for the console slot bars whose corners were empty: the
wallpaper, or the game, showed there. Run from anywhere; needs ImageMagick.

Arcade's ends were cut at an angle: its first 26 texels each side become the
housing beside them, mirrored, so its edges run straight to the screen's as on
the other bars. The others miss 12 texels a corner: each takes the nearest
solid one. Nothing else of a bar changes. Running it again changes nothing.
"""
import pathlib
import subprocess

HOME = pathlib.Path(__file__).resolve().parents[2] / "assets/home"
END = 26
CORNER = 8


def read(path):
    w, h = map(int, subprocess.check_output(["magick", "identify", "-format", "%w %h", path]).split())
    return w, h, bytearray(subprocess.check_output(["magick", path, "-depth", "8", "rgba:-"]))


def straight_ends(w, h, px):
    for y in range(h):
        row = y * w * 4
        for x in range(END):
            for to, at in ((x, 2 * END - 1 - x), (w - 1 - x, w - 2 * END + x)):
                px[row + to * 4:row + to * 4 + 4] = px[row + at * 4:row + at * 4 + 4]


def full_corners(w, h, px):
    src = bytes(px)
    for y in [*range(CORNER), *range(h - CORNER, h)]:
        for x in [*range(CORNER), *range(w - CORNER, w)]:
            if src[(y * w + x) * 4 + 3] == 255:
                continue
            # Towards the bar's middle, along the corner's diagonal.
            dx, dy = (1 if x < CORNER else -1), (1 if y < CORNER else -1)
            for d in range(1, CORNER):
                at = ((y + dy * d) * w + x + dx * d) * 4
                if src[at + 3] == 255:
                    to = (y * w + x) * 4
                    px[to:to + 4] = src[at:at + 4]
                    break


for name in ("arcade", "gg", "lynx", "ngp", "pokemini", "sms", "ws", "wsc"):
    for part in ("back", "front"):
        for theme in ("", "_dark", "_light"):
            path = HOME / f"slot_{part}_{name}{theme}.png"
            w, h, px = read(path)
            before = bytes(px)
            if name == "arcade":
                if before[3] == 255:
                    continue
                straight_ends(w, h, px)
            else:
                full_corners(w, h, px)
            if bytes(px) != before:
                subprocess.run(["magick", "-size", f"{w}x{h}", "-depth", "8", "rgba:-", "-define",
                                "png:compression-level=9", "-define", "png:exclude-chunks=date,time",
                                f"PNG32:{path}"], input=bytes(px), check=True)
                print(path.name)
