#!/usr/bin/env python3
"""slot.'s Nintendo DS slot bar: the PICO-8 bar (tools/pico8-mould/bar.py)
in the DS card's grey, its opening mirrored to the card's corners (cut on
the left, rounded on the right), in the three bar themes.

    python3 tools/nds-mould/bar.py [out_dir]

writes assets/home/slot_{back,front}_nds{,_dark,_light}.png.
"""
import importlib.util
import math
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("p8bar", ROOT / "tools" / "pico8-mould" / "bar.py")
bar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bar)

# The card's corners, seated (make.py's CUT 24 and R 8, x 240/312).
bar.CUT = 18
bar.ROUND = 6

bar.THEMES = {
    # the default card's own plastic (home_art.rs, nds: [58, 58, 62])
    "": dict(plastic=(62, 62, 67), floor=(26, 26, 29), ink_hi=96, ink_lo=32),
    "_dark": dict(plastic=(46, 48, 53), floor=(24, 25, 28), ink_hi=78, ink_lo=26),
    "_light": dict(plastic=(229, 228, 222), floor=(72, 74, 80), ink_hi=250, ink_lo=170),
}


def hole_path(variant, s):
    """The opening: the card's cut corner on the left, its round one on the right."""
    x0, x1, d = bar.HOLE[0] * s, bar.HOLE[1] * s, bar.DEPTH * s
    c, r = bar.CUT * s, bar.ROUND * s
    pts = [(x0, -s), (x1, -s)]
    for i in range(17):
        a = i * (math.pi / 2) / 16
        pts.append((x1 - r + r * math.cos(a), d - r + r * math.sin(a)))
    pts += [(x0 + c, d), (x0, d - c)]
    return pts


bar.hole_path = hole_path


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "assets" / "home"
    out.mkdir(parents=True, exist_ok=True)
    for suffix in bar.THEMES:
        back, front = bar.build("nds", suffix)
        back.save(out / f"slot_back_nds{suffix}.png", optimize=True)
        front.save(out / f"slot_front_nds{suffix}.png", optimize=True)
    print("wrote", out)


if __name__ == "__main__":
    main()
