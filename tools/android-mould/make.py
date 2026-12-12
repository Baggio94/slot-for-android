#!/usr/bin/env python3
"""slot.'s Android cart mould (3.5.0), from the kit Siham approved on
2026-12-10: the translucent cart kit (source/android_neutral_kit.png),
without its ANDROID lettering and its bottom tab, with slot.'s label (the
game's icon, its name on a band under it) and the Android navigation pill
under the window.

    python3 tools/android-mould/make.py

writes assets/home/android_*. The geometry is the mould's row in
crates/slot-ui/src/home_art.rs; change both together.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "assets" / "home"
SRC = HERE / "source" / "android_neutral_kit.png"
K = 3
BAND = (600, 705)          # the kit's rows of only straight sides, in the window's middle
GROW = BAND[1] - BAND[0]   # 105 px = 35 units more for the game's name
TEXT = (115, 962, 822, 1032)   # "— ANDROID —", in the kit's pixels
LABEL = (47, 92, 218, 218 + GROW // K)   # icon 218x218, the name 35 under it
RADIUS = 13.5
H = 406                    # the cart's height (the PICO-8's is 400)
# The kit's rows left out once stretched: plain plastic under the side
# notches, with the groove above the old tab (the sides are straight there).
CUT = (1118, 1166)
TAB_X = (362, 575)         # the kit's bottom tab, across the rim
# The back's rails, seen through clear plastic (Siham 2026-12-10): the top one
# just under the robot's feet, on the trapezoid's lower edge; the bottom one
# under the label's window, the pill between it and the front's inner frame.
TOP_RAIL = 76
BOTTOM_RAIL = 362
LOWER_EDGE = 1142 / 3      # the top of the front's inner frame, along the bottom
PILL_Y = ((BOTTOM_RAIL + 6) + LOWER_EDGE) / 2 + 2.2   # a little under midway
SCREW_Y = 57.5             # the front's two screws


def stretch(img):
    """Repeats BAND once under itself: everything below moves down GROW px."""
    w, h = img.size
    out = Image.new(img.mode, (w, h + GROW))
    out.paste(img.crop((0, 0, w, BAND[1])), (0, 0))
    out.paste(img.crop((0, BAND[0], w, BAND[1])), (0, BAND[1]))
    out.paste(img.crop((0, BAND[1], w, h)), (0, BAND[1] + GROW))
    return out


def erase_text(img):
    """Plain plastic where the lettering was: each column bridged from above
    to below the box, blurred across, with the plastic's own grain."""
    a = np.array(img).astype(np.float32)
    x0, y0, x1, y1 = TEXT
    y0, y1 = y0 + GROW, y1 + GROW
    top = a[y0 - 4:y0 - 1, x0:x1, :3].mean(0)
    bottom = a[y1 + 1:y1 + 4, x0:x1, :3].mean(0)
    # smooth across x so the bridge carries no trace of the edges above
    k = np.ones(31) / 31
    for arr in (top, bottom):
        for c in range(3):
            arr[:, c] = np.convolve(np.pad(arr[:, c], 15, mode="edge"), k, mode="valid")
    t = np.linspace(0, 1, y1 - y0)[:, None, None]
    fill = top[None] * (1 - t) + bottom[None] * t
    # grain measured on clean plastic beside the window
    clean = a[640:700, 40:120, 0]
    amp = float(np.std(clean - np.array(Image.fromarray(clean.astype(np.uint8)).filter(ImageFilter.GaussianBlur(3))).astype(np.float32)))
    rnd = np.random.default_rng(5)
    g = rnd.normal(0, amp, (y1 - y0, x1 - x0)).astype(np.float32)
    g = np.array(Image.fromarray(np.clip(g * 8 + 128, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.7))).astype(np.float32)
    g = (g - 128) / 8
    fill = fill + g[..., None]
    # feathered into the surroundings
    m = np.zeros((y1 - y0, x1 - x0), np.float32)
    m[4:-4, 6:-6] = 1
    m = np.array(Image.fromarray((m * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(3))).astype(np.float32)[..., None] / 255
    region = a[y0:y1, x0:x1, :3]
    a[y0:y1, x0:x1, :3] = region * (1 - m) + fill * m
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8), "RGBA")


def pill_mask(size, cx, cy, w, h):
    s = 4
    m = Image.new("L", (size[0] * s, size[1] * s), 0)
    ImageDraw.Draw(m).rounded_rectangle([(cx - w / 2) * s, (cy - h / 2) * s, (cx + w / 2) * s, (cy + h / 2) * s],
                                        radius=h / 2 * s, fill=255)
    return m.resize(size, Image.LANCZOS)


def shifted(m, dy):
    out = Image.new("L", m.size, 0)
    out.paste(m, (0, dy))
    return out


def sink(img, m, depth=5):
    """A sunk shape, lit from above: its floor darker, its lower lip lit."""
    r, g, b, a = img.split()
    l = r
    top = ImageChops.subtract(m, shifted(m, depth))
    bottom = ImageChops.subtract(m, shifted(m, -depth))
    l = ImageChops.subtract(l, m.point(lambda v: v * 30 // 255))
    l = ImageChops.subtract(l, top.point(lambda v: v * 40 // 255))
    l = ImageChops.add(l, bottom.point(lambda v: v * 46 // 255))
    # a soft lit rim just under it, on the plastic
    under = ImageChops.subtract(shifted(m, depth), m).filter(ImageFilter.GaussianBlur(1))
    l = ImageChops.add(l, under.point(lambda v: v * 30 // 255))
    return Image.merge("RGBA", [l, l, l, a])


def opacity(n):
    """The kit's rule: 64% on flat plastic, denser on the reliefs (red channel)."""
    a = np.array(n).astype(np.int32)
    v = np.minimum(208, 164 + np.round(np.abs(a[..., 0] - 128) * 0.4)).astype(np.uint8)
    v[a[..., 3] == 0] = 0
    return Image.merge("RGBA", [Image.fromarray(v)] * 3 + [Image.new("L", n.size, 255)])


def bottom_rebuilt(img):
    """Plain rim across the tab: the rim is the same along x beside it."""
    a = np.array(img)
    y0 = 1166
    src0, w = 236, TAB_X[0] - 236
    x = TAB_X[0]
    while x < TAB_X[1]:
        n = min(w, TAB_X[1] - x)
        a[y0:, x:x + n] = a[y0:, src0:src0 + n]
        x += n
    # soften the seams between the copies
    seams = list(range(TAB_X[0], TAB_X[1], w)) + [TAB_X[1]]
    for sx in seams:
        for dx in range(-3, 4):
            t = (dx + 3) / 6
            a[y0:, sx + dx, :3] = ((1 - t) * a[y0:, sx - 4, :3].astype(float) + t * a[y0:, sx + 4, :3].astype(float)).astype(np.uint8)
    return a


def neutral():
    """The kit's front: its window lengthened for the name, its lettering
    erased, CUT's rows left out, plain rim across the tab, the pill at PILL_Y."""
    src = Image.open(SRC).convert("RGBA")
    img = erase_text(stretch(src))
    a = bottom_rebuilt(img)
    out = np.concatenate([a[:CUT[0]], a[CUT[1]:]]).astype(np.float32)
    # the plastic's top-to-bottom fall jumps 2.4 at the cut: eased over 40 rows
    for i, y in enumerate(range(CUT[0] - 40, CUT[0])):
        out[y, :, :3] += 2.4 * (i + 1) / 40
    img = Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), "RGBA")
    return sink(img, pill_mask(img.size, img.width / 2, PILL_Y * K, 66 * K, 7 * K))


def outline_path(mask):
    a = np.array(mask)
    left, right = [], []
    for y in range(a.shape[0]):
        xs = np.where(a[y] >= 128)[0]
        if len(xs):
            left.append((xs[0] / K, y / K))
            right.append(((xs[-1] + 1) / K, y / K))
    pts = left + right[::-1]
    return " ".join(f"{'L' if i else 'M'}{x:.3f},{y:.3f}" for i, (x, y) in enumerate(pts)) + "Z"


def shell_svg(d):
    """The kit's back shell, H high, without the tab's block."""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="312" height="{H}" viewBox="0 0 312 {H}">'
            f'<defs><clipPath id="outline"><path d="{d}"/></clipPath></defs><g clip-path="url(#outline)">'
            f'<path d="{d}" fill="#ff00ff"/><rect x="10" y="10" width="292" height="{H - 20}" rx="34" fill="#800080"/>'
            f'<rect x="17" y="16" width="278" height="{H - 32}" rx="28" fill="none" stroke="#400040" stroke-width="2"/>'
            f'<g fill="#ff00ff" stroke="#400040" stroke-width="1"><rect x="21" y="20" width="9" height="{H - 43}" rx="3"/>'
            f'<rect x="282" y="20" width="9" height="{H - 43}" rx="3"/><rect x="31" y="{TOP_RAIL}" width="250" height="6" rx="2"/>'
            f'<rect x="31" y="{BOTTOM_RAIL:.2f}" width="250" height="6" rx="2"/><circle cx="34" cy="{SCREW_Y}" r="8"/><circle cx="279" cy="{SCREW_Y}" r="8"/></g>'
            f'<g fill="#400040"><circle cx="34" cy="{SCREW_Y}" r="3"/><circle cx="279" cy="{SCREW_Y}" r="3"/></g>'
            f'<path d="M99 18V58H74V{TOP_RAIL}M213 18V58H238V{TOP_RAIL}" fill="none" stroke="#ff00ff" stroke-width="4"/></g></svg>')


if __name__ == "__main__":
    n = neutral()
    assert n.size == (312 * K, H * K), n.size
    n.save(OUT / "android_neutral.png", optimize=True)
    opacity(n).save(OUT / "android_opacity.png", optimize=True)
    mask = n.split()[3]
    svg = shell_svg(outline_path(mask))
    (OUT / "android_shell.svg").write_text(svg)
    # One core of no chip, never opened: empty boards (single_core).
    empty = Image.new("RGBA", n.size, (0, 0, 0, 0))
    empty.save(OUT / "android_board.png", optimize=True)
    empty.save(OUT / "android_board_battery.png", optimize=True)
    (OUT / "android_chip.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="312" height="406" viewBox="0 0 312 406"></svg>\n')
    print("wrote", ", ".join(sorted(p.name for p in OUT.glob("android_*"))))
