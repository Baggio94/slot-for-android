#!/usr/bin/env python3
"""The Nintendo DS shelf's Default wallpaper mask (assets/wallpapers/NDS.png).

A 2048x2048 one-channel mask like the other shelves': 255 where the line is
drawn, 0 on the ground. Line drawings of the handheld's world: the open
two-screen handheld, a game card, a stylus, a star and a speech bubble,
scattered on a staggered grid, each turned a little.

usage: python3 tools/nds-mould/wallpaper.py assets/wallpapers/NDS.png
"""
import math
import random
import sys

from PIL import Image, ImageDraw

SIZE = 2048
STEP = 200       # the grid's pitch
LINE = 7         # stroke width at 1x
SS = 2           # supersampling


def handheld(d, s):
    # the two screens' halves, hinged, with the screens and the pad
    d.rounded_rectangle([-60 * s, -72 * s, 60 * s, -6 * s], radius=10 * s, outline=255, width=LINE * s)
    d.rectangle([-34 * s, -60 * s, 34 * s, -18 * s], outline=255, width=LINE * s)
    d.rounded_rectangle([-60 * s, 2 * s, 60 * s, 68 * s], radius=10 * s, outline=255, width=LINE * s)
    d.rectangle([-30 * s, 14 * s, 30 * s, 56 * s], outline=255, width=LINE * s)
    d.line([(-50 * s, 35 * s), (-38 * s, 35 * s)], fill=255, width=LINE * s)
    d.line([(-44 * s, 29 * s), (-44 * s, 41 * s)], fill=255, width=LINE * s)
    for x, y in ((44, 28), (50, 38), (40, 40)):
        d.ellipse([(x - 3) * s, (y - 3) * s, (x + 3) * s, (y + 3) * s], fill=255)


def card(d, s):
    d.polygon([(-26 * s, -36 * s), (34 * s, -36 * s), (34 * s, 36 * s), (-34 * s, 36 * s),
               (-34 * s, -28 * s)], outline=255, width=LINE * s)
    d.rectangle([-24 * s, -14 * s, 24 * s, 26 * s], outline=255, width=LINE * s)
    for i in range(3):
        y = (-28 + i * 6) * s
        d.line([(-14 * s, y), (26 * s, y)], fill=255, width=(LINE - 3) * s)


def stylus(d, s):
    d.line([(-56 * s, 0), (44 * s, 0)], fill=255, width=(LINE + 5) * s)
    d.polygon([(44 * s, -6 * s), (62 * s, 0), (44 * s, 6 * s)], fill=255)
    d.line([(-56 * s, -10 * s), (-56 * s, 10 * s)], fill=255, width=LINE * s)


def star(d, s):
    pts = []
    for i in range(10):
        r = (34 if i % 2 == 0 else 14) * s
        a = -math.pi / 2 + i * math.pi / 5
        pts.append((r * math.cos(a), r * math.sin(a)))
    d.polygon(pts, outline=255, width=LINE * s)


def bubble(d, s):
    d.rounded_rectangle([-40 * s, -28 * s, 40 * s, 18 * s], radius=14 * s, outline=255, width=LINE * s)
    d.line([(-12 * s, 18 * s), (-22 * s, 36 * s), (4 * s, 18 * s)], fill=255, width=LINE * s)
    for x in (-18, 0, 18):
        d.ellipse([(x - 4) * s, -9 * s, (x + 4) * s, -1 * s], fill=255)


SHAPES = [handheld, card, stylus, star, bubble]


def stamp(image, shape, x, y, angle):
    tile = 200 * SS
    t = Image.new("L", (tile, tile), 0)
    d = ImageDraw.Draw(t)

    class Shifted:
        """Draws around the tile's centre."""
        def __getattr__(self, name):
            fn = getattr(d, name)
            def call(xy, *a, **k):
                def sh(p):
                    return (p[0] + tile / 2, p[1] + tile / 2)
                if isinstance(xy, list) and xy and isinstance(xy[0], tuple):
                    xy = [sh(p) for p in xy]
                elif isinstance(xy, list):
                    xy = [xy[0] + tile / 2, xy[1] + tile / 2, xy[2] + tile / 2, xy[3] + tile / 2]
                return fn(xy, *a, **k)
            return call
    shape(Shifted(), SS)
    t = t.rotate(angle, resample=Image.BICUBIC).resize((tile // SS, tile // SS), Image.LANCZOS)
    image.paste(255, (int(x - tile // SS / 2), int(y - tile // SS / 2)), t)


def main(out):
    image = Image.new("L", (SIZE, SIZE), 0)
    rng = random.Random(15)
    for row in range(SIZE // STEP + 2):
        for col in range(SIZE // STEP + 2):
            x = col * STEP + (STEP // 2 if row % 2 else 0) + rng.randint(-14, 14)
            y = row * STEP + rng.randint(-14, 14)
            shape = SHAPES[(row * 2 + col * 3) % len(SHAPES)]
            stamp(image, shape, x, y, rng.uniform(-18, 18))
    image.save(out, optimize=True)


if __name__ == "__main__":
    main(sys.argv[1])
