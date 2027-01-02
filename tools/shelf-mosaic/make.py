#!/usr/bin/env python3
"""A shelf's Default wallpaper mask, from Siham's drawing on black.

The drawing is an RGB PNG, light ink on a black ground. The mask keeps its
size and how much ink each pixel holds, in 16 levels: 0 on the ground, 15
where the ink is full, the edges in between (4-bit grayscale, as
crates/slot-ui/src/mosaic.rs reads it; the themes give the colours). The
drawing's faint noise goes: under 4 it is ground, and the ink's own level
(its most common light grey) is full.

usage: python3 tools/shelf-mosaic/make.py N64_OLED.png assets/wallpapers/N64.png
       python3 tools/shelf-mosaic/make.py ARCADE_DARK.png assets/wallpapers/ARCADE.png --ground 20

For a dark RGB source whose ground is above black, --ground sets the
zero-coverage luminance. It defaults to 4, preserving existing conversions.
"""
import struct
import argparse
import zlib
from collections import Counter

NOISE = 4


def read_rgb(path):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    at, packed = 8, b""
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + size]
        if kind == b"IHDR":
            w, h, depth, colour, _, _, interlaced = struct.unpack(">IIBBBBB", body)
            assert (depth, colour, interlaced) == (8, 2, 0), "an 8-bit RGB PNG is expected"
        elif kind == b"IDAT":
            packed += body
        at += size + 12
    raw, stride = zlib.decompress(packed), w * 3
    rows, before = [], bytearray(stride)
    for y in range(h):
        start = y * (stride + 1)
        how, row = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            left = row[i - 3] if i >= 3 else 0
            up, corner = before[i], before[i - 3] if i >= 3 else 0
            if how == 1:
                row[i] = (row[i] + left) & 255
            elif how == 2:
                row[i] = (row[i] + up) & 255
            elif how == 3:
                row[i] = (row[i] + (left + up) // 2) & 255
            elif how == 4:
                p = left + up - corner
                near = min((abs(p - left), 0, left), (abs(p - up), 1, up), (abs(p - corner), 2, corner))[2]
                row[i] = (row[i] + near) & 255
        rows.append(row)
        before = row
    return w, h, rows


def main(source, out, ground=NOISE):
    w, h, rows = read_rgb(source)
    light = [[0.2126 * r[x] + 0.7152 * r[x + 1] + 0.0722 * r[x + 2] for x in range(0, w * 3, 3)] for r in rows]
    ink = Counter(round(v) for row in light for v in row if v > 128).most_common(1)[0][0]
    packed = bytearray()
    for row in light:
        levels = [round(15 * min(max((v - ground) / (ink - ground), 0), 1)) for v in row]
        levels += [0] * (w % 2)
        packed.append(0)
        packed += bytes(a << 4 | b for a, b in zip(levels[::2], levels[1::2]))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    with open(out, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 4, 0, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(bytes(packed), 9)) + chunk(b"IEND", b""))
    print(f"{out}: {w}x{h}, ink {ink}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="8-bit RGB source PNG")
    parser.add_argument("out", help="4-bit grayscale mask PNG to write")
    parser.add_argument("--ground", type=int, default=NOISE,
                        help="zero-coverage luminance, 0 to 127 (default: 4)")
    args = parser.parse_args()
    if not 0 <= args.ground < 128:
        parser.error("--ground must be between 0 and 127")
    main(args.source, args.out, args.ground)
