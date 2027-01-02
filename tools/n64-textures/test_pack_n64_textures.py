"""scripts/pack-n64-textures.py: a pack made smaller gives the game the same textures."""
import importlib.util
import io
import json
import pathlib
import random
import struct
import subprocess
import tempfile
import unittest
import zlib
from unittest import mock

SCRIPT = pathlib.Path(__file__).parents[2] / "scripts" / "pack-n64-textures.py"
spec = importlib.util.spec_from_file_location("pack_n64_textures", SCRIPT)
packer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(packer)

NAME = "TEST GAME_HIRESTEXTURES.hts"
OPTIONS = 0x40220000
RGBA8 = 0x8058
GZ = 0x80000000


def texture(width, height, data, stored=RGBA8):
    return struct.pack("<IIIHHBHI", width, height, stored, 0x1908, 0x1401, 1, 0x0302, len(data)) + data


def hts(textures, index):
    """An .hts as GLideN64 writes one. [index]: (checksum, N64 format, which texture)."""
    places, body = [], b""
    for one in textures:
        places.append(16 + len(body))
        body += one
    entries = b"".join(struct.pack("<QQ", checksum, kind << 48 | places[which]) for checksum, kind, which in index)
    return struct.pack("<IIq", 0x08000000, OPTIONS, 16 + len(body)) + body + struct.pack("<i", len(index)) + entries


def as_the_game_reads(pack):
    """Every texture of [pack] under its checksum and N64 format, read as
    GLideN64 does (TxFileStorage::load, then readData)."""
    file = io.BytesIO(pack)
    version, options, at = struct.unpack("<IIq", file.read(16))
    assert (version, options) == (0x08000000, OPTIONS)
    file.seek(at)
    count, = struct.unpack("<i", file.read(4))
    entries = [struct.unpack("<QQ", file.read(16)) for _ in range(count)]
    assert file.read() == b""
    found = {}
    for checksum, value in entries:
        file.seek(value & (1 << 48) - 1)
        width, height, stored, *rest, size = struct.unpack("<IIIHHBHI", file.read(23))
        data = file.read(size)
        if stored & GZ:
            data = zlib.decompress(data)
        found[checksum, value >> 48] = (width, height, stored & ~GZ, rest, data)
    return found


FLAT = bytes([200, 30, 30, 255]) * 64 * 64
NOISE = random.Random(64).randbytes(32 * 32 * 4)
SKY = bytes(i // 64 % 256 for i in range(128 * 128 * 4))
PACK = hts(
    # The last one is already compressed, as GLideN64 may store it.
    [texture(64, 64, FLAT), texture(32, 32, NOISE), texture(128, 128, SKY),
     texture(128, 128, zlib.compress(SKY, 1), RGBA8 | GZ)],
    # One checksum in two N64 formats; two checksums for one texture.
    [(0xAAAABBBBCCCCDDDD, 2, 0), (0xAAAABBBBCCCCDDDD, 0x0402, 2), (7, 3, 1), (0xFFFFFFFFFFFFFFFF, 3, 1), (9, 0xFFFF, 3)])


class PackTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        self.out = self.folder / "out"

    def prepare(self, content, name=NAME):
        """Runs the script on a pack; returns its catalog entry and what lands in the player's folder."""
        source = self.folder / name
        source.write_bytes(content)
        words = ["pack", str(source), "--title", "Test", "--author", "Someone", "--version", "1.0",
                 "--url", "https://example.invalid/test.zst", "--out", str(self.out)]
        with mock.patch("sys.argv", words), mock.patch("sys.stdout", io.StringIO()):
            packer.main()
        self.assertEqual(source.read_bytes(), content, "the pack itself is never touched")
        entry, = json.loads((self.out / "catalog.json").read_text())["packs"]
        landed = subprocess.run(["zstd", "-q", "-d", "-c", str(self.out / "test.zst")],
                                stdout=subprocess.PIPE, check=True).stdout
        return entry, landed

    def test_every_texture_looks_the_same_from_the_smaller_pack(self):
        entry, landed = self.prepare(PACK)
        self.assertEqual(as_the_game_reads(landed), as_the_game_reads(PACK))
        self.assertLess(len(landed), len(PACK) // 4)
        self.assertEqual(entry["size"], len(landed))
        self.assertEqual(sum(entry["blocks"]), (self.out / "test.zst").stat().st_size)

    def test_a_newer_version_knows_the_ones_it_replaces(self):
        first, _ = self.prepare(PACK)
        self.assertNotIn("older", first)
        self.assertNotIn("older", self.prepare(PACK)[0], "the same pack again isn't a newer one")
        second, _ = self.prepare(hts([texture(64, 64, FLAT)], [(7, 3, 0)]))
        third, _ = self.prepare(hts([texture(32, 32, NOISE)], [(7, 3, 0)]))
        self.assertEqual(second["older"], [first["size"]])
        self.assertEqual(third["older"], sorted([first["size"], second["size"]]))

    def test_a_pack_that_gains_nothing_takes_no_more_room(self):
        content = hts([texture(32, 32, NOISE)], [(7, 3, 0)])
        _, landed = self.prepare(content)
        self.assertEqual(landed, content)

    def test_a_pack_over_4_gb_is_offered_once_it_fits_on_a_card(self):
        with mock.patch.object(packer, "FAT32", len(PACK) // 2):
            entry, _ = self.prepare(PACK)
        self.assertLess(entry["size"], len(PACK) // 2)

    def test_a_pack_still_too_big_is_not_offered(self):
        with mock.patch.object(packer, "FAT32", 1000), self.assertRaisesRegex(SystemExit, "over 4 GB"):
            self.prepare(PACK)
        self.assertFalse((self.out / "catalog.json").exists())

    def test_a_texture_that_changed_is_never_offered(self):
        def one_pixel_off(entry, shrink=packer.smaller):
            head, data = entry
            return shrink((head, bytes([data[0] ^ 1]) + data[1:]))
        with mock.patch.object(packer, "smaller", one_pixel_off), self.assertRaisesRegex(SystemExit, "changed"):
            self.prepare(PACK)
        self.assertFalse((self.out / "catalog.json").exists())

    def test_a_pack_cut_short_is_not_offered(self):
        for cut in (len(PACK) - 5, len(PACK) // 2, 10):
            with self.subTest(cut=cut), self.assertRaisesRegex(SystemExit, "cut short"):
                self.prepare(PACK[:cut])
        self.assertFalse((self.out / "catalog.json").exists())

    def test_an_htc_pack_stays_as_it_is(self):
        content = b"already compressed whole" * 100
        entry, landed = self.prepare(content, NAME.replace(".hts", ".htc"))
        self.assertEqual(landed, content)
        self.assertEqual(entry["size"], len(content))


if __name__ == "__main__":
    unittest.main()
