"""The pattern behind a band's logo, reaching as far on both sides of it.

Watomsk's grids and mazes are drawn for a whole bezel: cut around a logo,
one side went further than the other (Genesis, Mega Drive, Master System, PC
Engine, arcade). The longer side fades as the other one does; the logo itself
is not touched, and a band already even barely changes.

usage: python3 tools/watomsk-overlays/even_bands.py assets/watomsk/genesis-band.png ...
Needs ImageMagick. Run once on a band just exported (export.py, arcade.sh).
"""
import subprocess
import sys


def even(path):
    w, h = map(int, subprocess.check_output(["magick", "identify", "-format", "%w %h", path]).split())
    px = bytearray(subprocess.check_output(["magick", path, "-depth", "8", "rgba:-"]))
    ground = bytes(px[:3])

    def far(x, y):
        i = (y * w + x) * 4
        return max(abs(px[i + c] - ground[c]) for c in range(3))

    # The logo, as fit_overlay.rs finds it (logo_box).
    logo = [x for x in range(w) if sum(far(x, y) > 80 for y in range(h)) > 1]
    x0, x1 = logo[0], logo[-1] + 1
    middle, half = (x0 + x1 - 1) / 2, (x1 - x0) / 2
    # How bright the pattern is along the band, over more than its own step.
    reach = max(8, round(w * 0.02))
    peak = [max(far(x, y) for y in range(h)) for x in range(w)]
    near = lambda of, x: of[max(0, x - reach):x + reach + 1]
    widest = [max(near(peak, x)) for x in range(w)]
    light = [sum(near(widest, x)) / len(near(widest, x)) for x in range(w)]
    for x in range(w):
        out = abs(x - middle) - half
        if out <= 0:
            continue
        other = round(2 * middle - x)
        gain = min(1.0, (light[other] if 0 <= other < w else 0.0) / max(light[x], 1e-3))
        gain = 1 + (gain - 1) * min(1.0, out / reach)
        gain *= max(0.0, min(1.0, (min(middle, w - 1 - middle) - abs(x - middle)) / reach))
        for y in range(h):
            i = (y * w + x) * 4
            for c in range(3):
                px[i + c] = round(ground[c] + (px[i + c] - ground[c]) * gain)
    subprocess.run(["magick", "-size", f"{w}x{h}", "-depth", "8", "rgba:-",
                    "-define", "png:exclude-chunk=date,time", f"PNG32:{path}"], input=bytes(px), check=True)


for band in sys.argv[1:]:
    even(band)
