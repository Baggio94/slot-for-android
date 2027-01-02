#!/usr/bin/env python3
"""Prepares an N64 HD texture pack for slot.'s own downloads.

    scripts/pack-n64-textures.py PACK.hts --title "Banjo-Tooie Reloaded" \
        --author GhostlyDark --version 0.1.1 --url https://.../banjo-tooie.zst \
        --out DIR

PACK is GLideN64's own file, under its own name (<GAME>_HIRESTEXTURES.hts).
It writes DIR/<name in the url> and puts the pack in DIR/catalog.json, in
place of the same game's older one, whose size is kept ("older"): slot. knows
by it a pack it gave before, and offers the new one in Nintendo 64 > HD
Textures. --note is said in the offer in place of "They can slow some games
down a little." (a pack of texts and icons only). The download is a row of zstd frames,
8 MB of the pack each, with their checksums: slot. unpacks it while it comes
and goes on from the last whole block after a cut (TexturePacks.kt).
Needs the zstd command.

An .hts is made smaller first: each of its textures is zlib-compressed on its
own, as GLideN64's own format allows (GL_TEXFMT_GZ, TxFileStorage::readData),
so the game still reads one texture at a time. Super Mario 64 Reloaded goes
from 699 to 229 MB in the folder, for 221 MB to download instead of 198. Every
texture is read back and compared with the pack's before anything is written
to the catalog. An .htc is already compressed whole: it stays as it is.
"""
import argparse
import concurrent.futures
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import zlib

BLOCK = 8 * 1024 * 1024
MARK = "_HIRESTEXTURES."
FAT32 = 1 << 32

# An .hts (TxCache.cpp, TxFileStorage): its version, its options and where its
# index is, then the textures, then the index. A texture is its head (width,
# height, format, texture format, pixel type, hires, N64 format, data size)
# and its data. The index gives each checksum its texture's place, under the
# N64 format in the top 16 bits.
HTS_VERSION = 0x08000000
HTS_HEAD = struct.Struct("<IIq")
HTS_COUNT = struct.Struct("<i")
HTS_ENTRY = struct.Struct("<QQ")
TEXTURE = struct.Struct("<IIIHHBHI")
FORMAT, SIZE = 2, 7
GZ = 0x80000000
PLACE = (1 << 48) - 1
BATCH = 64 * 1024 * 1024


def compress(block):
    return subprocess.run(["zstd", "-q", "-19", "--check", "-c"], input=block,
                          stdout=subprocess.PIPE, check=True).stdout


def exactly(file, size):
    data = file.read(size)
    if len(data) != size:
        raise ValueError("the pack is cut short")
    return data


def read_index(file):
    """The pack's options and its index: (checksum, place) for each texture."""
    file.seek(0)
    version, options, at = HTS_HEAD.unpack(exactly(file, HTS_HEAD.size))
    if version != HTS_VERSION or at <= HTS_HEAD.size:
        raise ValueError("not a whole pack in GLideN64's present .hts format")
    file.seek(at)
    count, = HTS_COUNT.unpack(exactly(file, HTS_COUNT.size))
    if count <= 0:
        raise ValueError("the pack has no texture")
    return options, [HTS_ENTRY.unpack(exactly(file, HTS_ENTRY.size)) for _ in range(count)]


def read_texture(file, place):
    file.seek(place)
    head = TEXTURE.unpack(exactly(file, TEXTURE.size))
    return head, exactly(file, head[SIZE])


def smaller(texture):
    """The texture compressed, or as it was when that gains nothing."""
    head, data = texture
    if head[FORMAT] & GZ:
        return texture
    packed = zlib.compress(data, 9)
    if len(packed) >= len(data):
        return texture
    head = list(head)
    head[FORMAT] |= GZ
    head[SIZE] = len(packed)
    return tuple(head), packed


def shrink(source, out):
    """Writes the pack [source] to [out] with each texture compressed."""
    options, index = read_index(source)
    places = sorted({value & PLACE for _, value in index})
    moved = {}
    out.write(HTS_HEAD.pack(HTS_VERSION, options, -1))
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        batch, size = [], 0
        for number, place in enumerate(places, 1):
            texture = read_texture(source, place)
            batch.append((place, texture))
            size += len(texture[1])
            if size < BATCH and number < len(places):
                continue
            for (old, _), (head, data) in zip(batch, pool.map(smaller, [t for _, t in batch])):
                moved[old] = out.tell()
                out.write(TEXTURE.pack(*head))
                out.write(data)
            batch, size = [], 0
    end = out.tell()
    out.write(HTS_COUNT.pack(len(index)))
    for checksum, value in index:
        out.write(HTS_ENTRY.pack(checksum, value & ~PLACE | moved[value & PLACE]))
    out.seek(0)
    out.write(HTS_HEAD.pack(HTS_VERSION, options, end))
    out.flush()


def plain(texture):
    """The texture as the game gets it: its head without how it is stored."""
    head, data = texture
    if head[FORMAT] & GZ:
        data = zlib.decompress(data)
    return head[:FORMAT] + (head[FORMAT] & ~GZ,) + head[FORMAT + 1:SIZE], data


def compare(source, shrunk):
    """Raises unless [shrunk] gives every texture of [source], unchanged."""
    options, index = read_index(source)
    new_options, new_index = read_index(shrunk)
    if options != new_options or len(index) != len(new_index):
        raise ValueError("the smaller pack isn't the same pack")
    for (checksum, value), (new_checksum, new_value) in zip(index, new_index):
        if checksum != new_checksum or value & ~PLACE != new_value & ~PLACE or \
                plain(read_texture(source, value & PLACE)) != plain(read_texture(shrunk, new_value & PLACE)):
            raise ValueError(f"texture {checksum:016x} changed")
    return len(index)


def write_download(source, target):
    """Writes [source]'s zstd frames to [target]; returns their sizes."""
    blocks = []
    with target.open("wb") as out, concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        while True:
            batch = [b for b in (source.read(BLOCK) for _ in range(os.cpu_count())) if b]
            if not batch:
                return blocks
            for frame in pool.map(compress, batch):
                out.write(frame)
                blocks.append(len(frame))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("pack", type=pathlib.Path)
    for name in ("title", "author", "version", "url"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--note", default="")
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    name = args.pack.name
    if MARK not in name or not name.endswith((".hts", ".htc")):
        sys.exit(f"{name}: not a GLideN64 pack's name")
    if not args.url.startswith("https://"):
        sys.exit("the url must be https")
    args.out.mkdir(parents=True, exist_ok=True)
    with args.pack.open("rb") as pack, tempfile.TemporaryFile(dir=args.out) as shrunk:
        source = pack
        if name.endswith(".hts"):
            try:
                shrink(pack, shrunk)
                textures = compare(pack, shrunk)
            except (ValueError, zlib.error) as error:
                sys.exit(f"{name}: {error}")
            source = shrunk
            print(f"{name}: {textures} textures, the same once read back")
        size = source.seek(0, os.SEEK_END)
        if size >= FAT32:
            sys.exit(f"{name}: over 4 GB, too big for a FAT32 card")
        source.seek(0)
        blocks = write_download(source, args.out / args.url.rsplit("/", 1)[1])
    catalog = args.out / "catalog.json"
    packs = json.loads(catalog.read_text())["packs"] if catalog.exists() else []
    ident = name.split(MARK)[0]
    older = sorted({old for pack in packs if pack["ident"] == ident
                    for old in [pack["size"], *pack.get("older", [])]} - {size})
    packs = [pack for pack in packs if pack["ident"] != ident]
    packs.append({"ident": ident, "title": args.title, "author": args.author, "version": args.version,
                  "file": name, "url": args.url, "size": size, "block": BLOCK, "blocks": blocks,
                  **({"note": args.note} if args.note else {}), **({"older": older} if older else {})})
    packs.sort(key=lambda pack: pack["ident"].lower())
    catalog.write_text(json.dumps({"version": 1, "packs": packs}, indent=1) + "\n")
    print(f"{args.url.rsplit('/', 1)[1]}: {sum(blocks) / 1e6:.0f} MB to download, {size / 1e6:.0f} MB in the folder, {len(blocks)} blocks")


if __name__ == "__main__":
    main()
