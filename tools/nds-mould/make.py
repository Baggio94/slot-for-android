#!/usr/bin/env python3
"""slot.'s Nintendo DS game card mould, drawn from code like the PICO-8 cart
(tools/pico8-mould/make.py): the neutral front shell the card's colour is
blended onto, the back shell, the board with and without its battery, and
the chip.

    python3 tools/nds-mould/make.py

writes assets/home/nds_*. The geometry is the mould's row in
crates/slot-ui/src/home_art.rs; change both together.

The card stands upright as the real one does (33 x 35 mm), measured on
ScreenScraper's front renders (support-2D): the label fills the face to 4.6%
from the top and 8.9% from each side, at the labels' own shape (0.9 wide for
1 tall), a bare lip under it, the bottom-left corner cut, the slot bar's
opening (bar.py) at its shape.
"""
import random
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "home"
FONT = ROOT / "crates" / "slot-ui" / "assets" / "label.ttf"

W, H = 312, 341          # logical size (HOME_CART_W, the mould's h)
K = 3                    # FRONT_K and BOARD_K
CUT = 24                 # the bottom-left corner cut
R = 8                    # the other corners' radius
LABEL = (28, 16, 256, 283)          # the label well
WINDOW = (24, 12, 264, 291)         # the recess around it
LIP = 320                           # the step across the bare lip
FOOTPRINTS = [(44.0, 176.0, 104.0, 52.0), (164.0, 176.0, 104.0, 52.0)]
TITLE = (100.0, 104.0, 112.0, 31.0)
POSTS = 40                          # the screw posts' height
NEUTRAL = 128


def outline(k):
    """The card's silhouette at scale k, antialiased."""
    big = 4
    s = k * big
    m = Image.new("L", (W * s, H * s), 0)
    d = ImageDraw.Draw(m)
    r, cut = R * s, CUT * s
    d.rounded_rectangle([0, 0, W * s - 1, H * s - 1], radius=r, fill=255)
    # the cut corner: a straight chamfer instead of the round one
    d.polygon([(0, H * s), (cut, H * s), (0, H * s - cut)], fill=0)
    return m.resize((W * k, H * k), Image.LANCZOS)


def grain(size, amount, seed):
    rnd = random.Random(seed)
    g = Image.new("L", size)
    g.putdata([128 + rnd.randint(-amount, amount) for _ in range(size[0] * size[1])])
    return g.filter(ImageFilter.GaussianBlur(0.7))


def neutral():
    k = K
    w, h = W * k, H * k
    mask = outline(k)
    body = Image.new("L", (w, h))
    bd = ImageDraw.Draw(body)
    for y in range(h):
        t = y / h
        bd.line([(0, y), (w, y)], fill=int(NEUTRAL + 12 - 22 * t))
    body = ImageChops.add(body, grain((w, h), 5, 8), 1.0, -128)
    d = ImageDraw.Draw(body)
    # Rim light on the top and left edges, shade on the bottom and right.
    edge = ImageChops.subtract(mask, mask.filter(ImageFilter.MinFilter(2 * k + 1)))
    lit = Image.linear_gradient("L").rotate(180).resize((w, h))
    body.paste(170, (0, 0), ImageChops.multiply(edge, lit))
    body.paste(80, (0, 0), ImageChops.multiply(edge, lit.rotate(180)))
    # The shallow recess the label sits in.
    x, y, ww, wh = WINDOW
    d.rounded_rectangle([x * k, y * k, (x + ww) * k, (y + wh) * k], radius=6 * k, fill=96)
    d.rounded_rectangle([x * k, y * k, (x + ww) * k, (y + wh) * k], radius=6 * k,
                        outline=70, width=2 * k)
    d.line([((x + 6) * k, (y + wh) * k), ((x + ww - 6) * k, (y + wh) * k)], fill=150, width=k)
    lx, ly, lw, lh = LABEL
    d.rectangle([lx * k, ly * k, (lx + lw) * k - 1, (ly + lh) * k - 1], fill=NEUTRAL)
    # The step across the bare lip under the label, clear of the cut corner.
    d.line([((CUT + 4) * k, LIP * k), ((W - 10) * k, LIP * k)], fill=88, width=k)
    d.line([((CUT + 4) * k, (LIP + 1) * k), ((W - 10) * k, (LIP + 1) * k)], fill=150, width=k)
    rgba = Image.merge("RGBA", [body, body, body, mask])
    rgba.save(OUT / "nds_neutral.png", optimize=True)


def board(battery):
    k = K
    w, h = W * k, H * k
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    green, dark, trace = (40, 120, 72), (24, 82, 48), (60, 146, 92)
    gold, silk = (226, 174, 40), (238, 240, 232)
    x0, y0, x1, y1 = 12 * k, 12 * k, (W - 12) * k, (H - 8) * k
    d.rounded_rectangle([x0, y0, x1, y1], radius=8 * k, fill=green, outline=dark, width=2 * k)
    rnd = random.Random(3)
    # Traces from the contacts up to the footprints.
    for i in range(17):
        x = (40 + i * 14.5) * k
        top = (232 + rnd.randint(0, 30)) * k
        d.line([(x, top), (x, 298 * k)], fill=trace, width=k + 1)
    for _ in range(30):
        vx, vy = rnd.randint(30, 280) * k, rnd.randint(60, 286) * k
        d.ellipse([vx - 2 * k, vy - 2 * k, vx + 2 * k, vy + 2 * k], fill=dark)
    # The card's 17 contacts along the bottom edge.
    for i in range(17):
        x = (40 + i * 14.5) * k
        d.rounded_rectangle([x - 4 * k, 300 * k, x + 4 * k, 328 * k], radius=k, fill=gold)
    for fx, fy, fw, fh in FOOTPRINTS:
        n = 14
        for i in range(n):
            px = (fx + 6 + i * (fw - 12) / (n - 1)) * k
            for py in (fy - 6, fy + fh + 1):
                d.rectangle([px - 2 * k, py * k, px + 2 * k, (py + 5) * k], fill=silk)
        d.rectangle([fx * k, fy * k, (fx + fw) * k, (fy + fh) * k], outline=silk, width=k)
    tx, ty, tw, th = TITLE
    for i in range(8):
        px = (tx + 8 + i * (tw - 16) / 7) * k
        for py in (ty - 5, ty + th + 1):
            d.rectangle([px - 2 * k, py * k, px + 2 * k, (py + 4) * k], fill=silk)
    for hx in (34, W - 34):
        d.ellipse([(hx - 8) * k, (POSTS - 8) * k, (hx + 8) * k, (POSTS + 8) * k], fill=silk)
        d.ellipse([(hx - 5) * k, (POSTS - 5) * k, (hx + 5) * k, (POSTS + 5) * k], fill=(20, 20, 20, 255))
    if battery:
        bx, by, br = 262, 140, 18
        d.ellipse([(bx - br) * k, (by - br) * k, (bx + br) * k, (by + br) * k],
                  fill=(186, 188, 192), outline=(120, 122, 126), width=2 * k)
        d.ellipse([(bx - br + 5) * k, (by - br + 5) * k, (bx + br - 5) * k, (by + br - 5) * k],
                  outline=(214, 216, 220), width=k)
    else:
        bx, by = 262, 140
        for dx in (-12, 12):
            d.rectangle([(bx + dx - 4) * k, (by - 6) * k, (bx + dx + 4) * k, (by + 6) * k], fill=silk)
    name = "nds_board_battery.png" if battery else "nds_board.png"
    img.save(OUT / name, optimize=True)


def shell_svg():
    """The back shell: plastic, a floor inset 8, the wall's shade and two posts."""
    def path(inset):
        i = inset
        r, cut = max(R - i / 2, 4), CUT - i / 2
        return (f"M{i + r} {i} L{W - i - r} {i} Q{W - i} {i} {W - i} {i + r} "
                f"L{W - i} {H - i - r} Q{W - i} {H - i} {W - i - r} {H - i} "
                f"L{i + cut} {H - i} L{i} {H - i - cut} L{i} {i + r} Q{i} {i} {i + r} {i} Z")
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">
  <defs><linearGradient id="wallShade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#000" stop-opacity=".6"/><stop offset=".06" stop-color="#000" stop-opacity="0"/></linearGradient></defs>
  <path d="{path(0)}" fill="#ff00ff"/>
  <path d="{path(8)}" fill="#800080"/>
  <path d="{path(8)}" fill="url(#wallShade)"/>
  <circle cx="34" cy="{POSTS}" r="9" fill="#ff00ff" stroke="#400040" stroke-width="1.24"/>
  <circle cx="34" cy="{POSTS}" r="4" fill="#400040"/>
  <circle cx="{W - 34}" cy="{POSTS}" r="9" fill="#ff00ff" stroke="#400040" stroke-width="1.24"/>
  <circle cx="{W - 34}" cy="{POSTS}" r="4" fill="#400040"/>
</svg>
'''
    (OUT / "nds_shell.svg").write_text(svg)


def chip_svg():
    (OUT / "nds_chip.svg").write_text((OUT / "md_chip.svg").read_text())


if __name__ == "__main__":
    neutral()
    board(False)
    board(True)
    shell_svg()
    chip_svg()
    print("wrote", ", ".join(sorted(p.name for p in OUT.glob("nds_*"))))
