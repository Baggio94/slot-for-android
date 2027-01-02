#!/usr/bin/env python3
"""Draw the opened board and back shell of the Game Boy family's bigger carts,
in the style of board.svg and gb_board.svg (see gen.py): same colours, pins,
vias, fingers and shells, laid out on each mould's own outline.

Writes, into assets/special/:
  <mould>_open_board.svg  its board without the cores' footprints (board.rs
                          draws them); the line marked "two" goes when a
                          main Pokemon game, given that shape in Cart Studio,
                          has PokeDaisy's chip too
  <mould>_open_shell.svg  its back shell, in board.svg's placeholder colours
"""
import pathlib, random, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from gen import (CHIP, DEEP, DOT, EDGE, FLOOR, GOLD, GREEN, LIGHT, METAL, METAL_EDGE, METAL_RING, PIN, PLASTIC, SILK,
                 TRACE, VIA, VIA_IN, YELLOW, YELLOW_EDGE, YELLOW_IN, n, silk_box, svg)

U = 1.5
CAP = "#b8905e"
RED, BLUE, DARK = "#c8402f", "#3563b0", "#2a2a2e"


def rect(x, y, w, h, fill, r=0.0, stroke=None, sw=.6):
    return (f'<rect x="{n(x)}" y="{n(y)}" width="{n(w)}" height="{n(h)}" rx="{n(r)}" fill="{fill}"'
            + (f' stroke="{stroke}" stroke-width="{n(sw * U)}"' if stroke else "") + "/>")


def circ(x, y, r, fill, stroke=None, sw=.6):
    return (f'<circle cx="{n(x)}" cy="{n(y)}" r="{n(r)}" fill="{fill}"'
            + (f' stroke="{stroke}" stroke-width="{n(sw * U)}"' if stroke else "") + "/>")


def line(d, colour, w):
    return f'<path d="{d}" fill="none" stroke="{colour}" stroke-width="{n(w)}" stroke-linecap="round" stroke-linejoin="round"/>'


class Board:
    def __init__(self, w, h, path, area, fingers, seed):
        self.w, self.h, self.path, self.area = w, h, path, area
        self.fingers, self.parts, self.two, self.over, self.keep, self.rnd = fingers, [], [], [], [], random.Random(seed)
        self.extra_vias = []
        self.pegs = []

    def block(self, x, y, w, h, by=5):
        self.keep.append((x - by, y - by, x + w + by, y + h + by))

    # Parts, as the usual boards draw them.
    def chip_v(self, x, y, w, h, silk=False, into=None):
        """Pins above and below (the usual board's small chip)."""
        out = [silk_box(x - 5, y - 9, x + w + 5, y + h + 9)] if silk else []
        count = int((w - 2) // 4.6)
        at = x + (w - (count - 1) * 4.6) / 2 - 1.2
        for i in range(count):
            for py in (y - 4.6, y + h):
                out.append(rect(at + i * 4.6, py, 2.4, 4.6, PIN))
        out += [rect(x, y, w, h, CHIP, 1.5), circ(x + 5, y + h - 5, 1.6, DOT)]
        (self.parts if into is None else into).extend(out)
        self.block(x - 5, y - 9, w + 10, h + 18, 2)

    def chip_h(self, x, y, w, h, into=None):
        """Pins on its sides (the usual board's title chip)."""
        out = []
        count = int((h - 2) // 4.6)
        at = y + (h - (count - 1) * 4.6) / 2 - 1.2
        for i in range(count):
            for px in (x - 4.6, x + w):
                out.append(rect(px, at + i * 4.6, 4.6, 2.4, PIN))
        out += [rect(x, y, w, h, CHIP, 1.5), circ(x + 6, y + h - 6, 1.9, DOT)]
        (self.parts if into is None else into).extend(out)
        self.block(x - 5, y, w + 10, h, 3)

    def dip(self, x, y):
        """The pak board's eight-pin chip in its outline (34 x 44.5)."""
        self.parts.append(silk_box(x, y, x + 34, y + 44.5))
        for i in range(4):
            for py in (y + 3.5, y + 33):
                self.parts.append(rect(x + 4.5 + i * 7.5, py, 4, 8, PIN))
        self.parts += [rect(x + 2.5, y + 11, 29, 23, CHIP, 1.5), circ(x + 6, y + 30.5, 1.55, DOT)]
        self.block(x, y, 34, 44.5, 3)

    def square(self, x, y, side=42):
        """The pak board's square chip, for the title: its body's top left."""
        self.parts.append(silk_box(x - 10, y - 10, x + side + 10, y + side + 10, 3.5))
        count = (side - 6) // 7
        first = (side - (count - 1) * 7 - 4) / 2
        for i in range(count):
            o = first + i * 7
            self.parts += [rect(x + o, y - 7, 4, 7, PIN), rect(x + o, y + side, 4, 7, PIN),
                           rect(x - 7, y + o, 7, 4, PIN), rect(x + side, y + o, 7, 4, PIN)]
        self.parts += [rect(x, y, side, side, CHIP, 1.5), circ(x + 4.5, y + side - 4.5, 1.7, DOT)]
        self.block(x - 10, y - 10, side + 20, side + 20, 3)

    def cap(self, x, y, up=False, box=False):
        w, h = (4.8, 9) if up else (9, 4.8)
        if box:
            self.parts.append(f'<rect x="{n(x - 4)}" y="{n(y - 4)}" width="{n(w + 8)}" height="{n(h + 8)}" fill="none" '
                              f'stroke="{SILK}" stroke-width=".7" stroke-dasharray="1.8 1.2"/>')
        self.parts.append(rect(x, y, w, h, CAP))
        for k in (0, 1):
            self.parts.append(rect(x, y + k * (h - 2.1), w, 2.1, LIGHT) if up else rect(x + k * (w - 2.1), y, 2.1, h, LIGHT))
        self.block(x, y, w, h, 5)

    def diode(self, x, y):
        self.parts.append(f'<rect x="{n(x)}" y="{n(y)}" width="12" height="12" fill="none" stroke="{SILK}" stroke-width=".7" stroke-dasharray="1.8 1.2"/>')
        self.parts += [rect(x + 3, y + 2.2, 6, 3.6, CHIP), f'<path d="M{n(x + 3.8)} {n(y + 10.2)} l2.2 -2.4 l2.2 2.4 z" fill="{SILK}"/>']
        self.block(x, y, 12, 12, 3)

    def pad(self, x, y, gold=False):
        self.parts.append(rect(x, y, 15, 15, GOLD, 1.5) + rect(x + 5, y + 5, 5, 5, "#1a3d1a") if gold else rect(x, y, 9, 9, "#1a3d1a", 0, SILK, .5))
        self.block(x, y, 15 if gold else 9, 15 if gold else 9, 4)

    def cell(self, x, y, r, turn=41, into=None):
        """The save's cell in its yellow holder, as the pak board's."""
        k = r / 50
        out = [f'<g transform="rotate(-38 {n(x - 44 * k)} {n(y - 44 * k)})">' + rect(x - 57 * k, y - 50 * k, 26 * k, 12 * k, LIGHT, 1, METAL_EDGE)
               + rect(x - 40 * k, y - 46.5 * k, 4 * k, 5 * k, GREEN) + "</g>",
               circ(x, y, r, YELLOW, YELLOW_EDGE, .9), circ(x + k, y + .5 * k, 38 * k, YELLOW_IN),
               circ(x + k, y + .5 * k, 35 * k, METAL, METAL_EDGE, .9),
               f'<g transform="rotate({turn} {n(x - 16 * k)} {n(y - 5 * k)})">' + rect(x - 16 * k, y - 11 * k, 84 * k, 12 * k, LIGHT, 2.5 * k, METAL_EDGE)
               + f'<rect x="{n(x - 12 * k)}" y="{n(y - 7.5 * k)}" width="{n(65 * k)}" height="{n(5 * k)}" rx="{n(2.5 * k)}" fill="none" stroke="{METAL_RING}" stroke-width="{n(.6 * U)}"/></g>']
        (self.parts if into is None else into).extend(out)
        self.block(x - r, y - r, 2 * r, 2 * r, 4)

    def can(self, x, y, r):
        """A round metal can (the usual board's own)."""
        self.parts += [circ(x, y, r, METAL, METAL_EDGE, .9), circ(x, y, r * .76, "none", METAL_RING, .7)]
        self.block(x - r, y - r, 2 * r, 2 * r, 4)

    def crystal(self, x, y):
        self.parts += [line(f"M{x + 20} {y + 2.5} c6 0 6 -5.5 13 -5.5 M{x + 20} {y + 4.5} c6 0 6 5.5 13 5.5", PIN, 1.8),
                       rect(x, y, 22, 7, METAL, 2, METAL_EDGE), rect(x + 33, y - 6, 18, 6, METAL, 1.5, METAL_EDGE), rect(x + 33, y + 7, 18, 6, METAL, 1.5, METAL_EDGE)]
        self.block(x, y - 6, 51, 19, 4)

    def peg(self, x, y, big=True):
        """A hole in the board with the back shell's post in it."""
        self.pegs.append((x, y, big))
        self.block(x - (17 if big else 8), y - (17 if big else 8), 34 if big else 16, 34 if big else 16, 2)

    # The bare board: its outline, traces, vias and fingers.
    def free(self, x, y, by=0):
        x0, y0, x1, y1 = self.area
        return (x0 + 6 <= x <= x1 - 6 and y0 + 6 <= y <= y1 and not any(a - by < x < c + by and b - by < y < d + by for a, b, c, d in self.keep)
                and self.inside(x, y))

    def inside(self, x, y):
        pts, hit = self.path, False
        for (xa, ya), (xb, yb) in zip(pts, pts[1:] + pts[:1]):
            if (ya > y) != (yb > y) and x < (xb - xa) * (y - ya) / (yb - ya) + xa:
                hit = not hit
        return hit and all(abs(x - px) > 5 or abs(y - py) > 5 for px, py in pts)

    def route(self, tries):
        """Bundles of traces with a 45 degree bend, each ending on vias, over bare board only."""
        traces, vias = [], []
        used = []
        for _ in range(tries):
            x0, y0, x1, y1 = self.area
            x, y = self.rnd.uniform(x0, x1), self.rnd.uniform(y0, y1)
            down, side = self.rnd.choice((-1, 1)), self.rnd.choice((-1, 1))
            first, bend, last = self.rnd.randint(8, 34), self.rnd.randint(5, 14), self.rnd.randint(4, 30)
            flat = self.rnd.random() < .5
            bundle = []
            for k in range(self.rnd.randint(1, 4)):
                sx, sy = (x, y + 6.2 * k) if flat else (x + 6.2 * k, y)
                shift = k * 2.6 * side * down
                a = (sx + side * (first - shift), sy) if flat else (sx, sy + down * (first - shift))
                b = (a[0] + side * bend, a[1] + down * bend)
                c = (b[0] + side * last, b[1]) if flat else (b[0], b[1] + down * last)
                pts = [(sx, sy), a, b, c]
                walk = [(p[0] + (q[0] - p[0]) * t / 8, p[1] + (q[1] - p[1]) * t / 8) for p, q in zip(pts, pts[1:]) for t in range(9)]
                if not all(self.free(*w) and all((w[0] - u[0]) ** 2 + (w[1] - u[1]) ** 2 > 30 for u in used) for w in walk):
                    break
                bundle.append((pts, walk))
            for pts, walk in bundle:
                used += walk
                traces.append("M" + " L".join(f"{n(px)} {n(py)}" for px, py in pts))
                vias.append(pts[0])
                if self.rnd.random() < .6:
                    vias.append(pts[-1])
        return traces, vias

    def draw(self, tries=900):
        x0, _, x1, bottom = self.area
        count, height, gap, foot = self.fingers
        left, pitch = x0 + 9 + (x1 - x0 - 18) / count / 2, (x1 - x0 - 18) / count
        top = bottom - height - foot
        fx = [left + i * pitch for i in range(count)]
        d = "M" + " L".join(f"{n(x)} {n(y)}" for x, y in self.path) + " Z"
        s = [f'<path d="{d}" transform="translate(2.3 3)" fill="#000" opacity=".45" filter="url(#softer)"/>',
             f'<path d="{d}" fill="{GREEN}" stroke="{EDGE}" stroke-width="{n(.6 * U)}" stroke-linejoin="round"/>']
        for x, y, big in self.pegs:
            s.append(circ(x, y + (2 if big else 1), 16.5 if big else 7.5, FLOOR))
        self.area = (x0, self.area[1], x1, top - gap - 4)
        traces, vias = self.route(tries)
        for i, x in enumerate(fx):
            up = self.rnd.randint(8, 22)
            y0 = top - gap
            if gap and i % 8 != 7 and all(self.free(x, y0 - t, 1) or t < 5 for t in range(0, up, 2)):
                traces.append(f"M{n(x)} {n(y0)} V{n(y0 - up)}")
        s.append(f'<g fill="none" stroke="{TRACE}" stroke-width="{n(.9 * U)}" stroke-linejoin="round" stroke-linecap="round" opacity=".6">'
                 + "".join(f'<path d="{t}"/>' for t in traces) + "</g>")
        vias += [(x, top - gap) for x in fx] if gap else []
        s.append(f'<g fill="{VIA}">' + "".join(circ(x, y, 1.45 * U, VIA) for x, y in vias) + "</g>")
        s.append(f'<g fill="{VIA_IN}">' + "".join(circ(x, y, .6 * U, VIA_IN) for x, y in vias) + "</g>")
        s += [rect(x - pitch * .34, top, pitch * .68, height, GOLD, 1.2) for x in fx]
        for x, y, big in self.pegs:
            if big:
                s += [circ(x, y - 1, 11.2, PLASTIC, DEEP, .8), circ(x, y - 1, 4.5, DEEP)]
            else:
                s.append(circ(x, y, 5.6, PLASTIC, DEEP, .6))
        s += self.parts
        if self.two:
            s.append('<g id="two">' + "".join(self.two) + "</g>")
        s += self.over
        defs = '<filter id="softer" x="-10%" y="-10%" width="120%" height="120%"><feGaussianBlur stdDeviation="2.4"/></filter>'
        return svg(self.w, self.h, s, defs)


def motor(x, y, r, to):
    """The Rumble carts' and the gyro ones' round motor, its weight and wires."""
    tx, ty = to
    mid = (x + r + tx) / 2
    return [line(f"M{n(x + r - 3)} {n(y + 4)} C{n(mid)} {n(y + 16)} {n(mid)} {n(ty + 12)} {n(tx)} {n(ty - 2.5)}", RED, 2.2),
            line(f"M{n(x + r - 5)} {n(y + 9)} C{n(mid)} {n(y + 23)} {n(mid + 3)} {n(ty + 19)} {n(tx)} {n(ty + 3)}", BLUE, 2.2),
            rect(tx - 3, ty - 6, 8, 12, METAL, 1, METAL_EDGE),
            circ(x, y, r, CHIP), circ(x, y, r * .76, METAL, METAL_EDGE, .9), circ(x, y, r * .58, "none", METAL_RING, .7),
            f'<g transform="rotate(24 {n(x)} {n(y)})">' + rect(x - 4, y - 4, r * .98, 8, LIGHT, 2.5, METAL_EDGE) + "</g>", circ(x, y, 3, METAL_EDGE)]


def wall(contours, w, h, posts=(), squares=()):
    """A back shell: its rim in the game's plastic, its floor darker, the wall's shade at the top."""
    s = [f'<path d="{d}" fill="{PLASTIC}"/>' for d, _ in contours]
    for fill in (FLOOR, "url(#wallShade)"):
        for d, (cx, cy, kx, ky) in contours:
            if fill == FLOOR or d is contours[-1][0]:
                s.append(f'<path transform="translate({n(cx)} {n(cy)}) scale({kx} {ky}) translate({n(-cx)} {n(-cy)})" d="{d}" fill="{fill}"/>')
    for x, y in posts:
        s += [circ(x, y + 2, 14, DEEP), circ(x, y, 11.2, PLASTIC, DEEP, .8), circ(x, y, 4.5, DEEP)]
    s += [rect(x, y, 15, 15, PLASTIC, 1.5, DEEP) for x, y in squares]
    defs = ('<linearGradient id="wallShade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#000" stop-opacity=".6"/>'
            '<stop offset=".14" stop-color="#000" stop-opacity="0"/></linearGradient>')
    return svg(w, h, s, defs)


GB_RUMBLE = "M14 14 Q15 0 29 0 H283 Q297 0 298 14 L302 117 Q302 119 300 119 Q302 119 302 122 L303 184 Q303 203 294 214 V219 H292 V395 Q292 402 286 402 H26 Q20 402 20 395 V219 H18 V214 Q9 203 9 184 L10 122 Q10 119 12 119 Q10 119 10 117 Z"
RUMBLE = "M0 40 Q0 0 38 0 H322 Q360 0 360 40 V109 Q360 113 357 113 H347 V275 Q347 280 342 280 H18 Q13 280 13 275 V113 H3 Q0 113 0 109 Z"
GYRO_JP = "M0 161 Q2 94 9 55 Q14 27 47 17 Q100 0 180 0 Q260 0 313 17 Q346 27 351 55 Q358 94 360 161 Q360 166 356 166 H347 V325 Q347 330 342 330 H18 Q13 330 13 325 V166 H4 Q0 166 0 161Z"
GYRO = "M0 188 Q2 136 9 103 Q13 76 37 52 C43 46 40 31 68 19 Q112 0 180 0 Q248 0 292 19 C320 31 317 46 323 52 Q347 76 351 103 Q358 136 360 188 Q360 194 355 194 L348 192 V350 Q348 356 342 356 H18 Q12 356 12 350 V192 L5 194 Q0 194 0 188 Z"
TALL = "M0 100 Q3 49 9 33 Q15 17 34 13 Q102 0 180 0 Q258 0 326 13 Q345 17 351 33 Q357 49 360 100 Q360 104 356 104 H350 V267 Q350 272 345 272 H15 Q10 272 10 267 V104 H4 Q0 104 0 100 Z"
CAMERA = "M12 177 L35 170 V158 Q35 154 42 153 L91 146 H221 L270 153 Q277 154 277 158 V170 L300 177 Q302 178 302 181 V570 Q302 574 298 574 H14 Q10 574 10 570 V181 Q10 178 12 177 Z"
HEAD = "M66 90 a90 90 0 1 0 180 0 a90 90 0 1 0 -180 0 Z"

GBA_FINGERS = (32, 35, 0, 0)
GB_FINGERS = (27, 32, 5, 6)
# The cores' sockets on the GBA ones: 92 x 66, the first the title chip's place.
SOCKETS = (36, 134, 232)


def gba_row(b, y):
    """What the sockets' row keeps clear, and the title's chip in the first place."""
    for x in SOCKETS:
        b.block(x, y, 92, 66, 2)
    b.chip_h(44, y + 3, 76, 60, into=b.two)


def title_small(b, x, y, w=43, h=21):
    b.chip_v(x, y, w, h)


def gb_rumble():
    b = Board(312, 402, [(34, 69), (276, 69), (276, 126), (286, 126), (286, 301), (281, 301), (281, 319), (286, 319), (286, 391), (281, 396),
                         (31, 396), (26, 391), (26, 319), (31, 319), (31, 301), (26, 301), (26, 126), (34, 126)], (26, 69, 286, 396), GB_FINGERS, 7)
    b.square(188, 80, 38)
    b.dip(62, 78)
    b.cap(250, 86, True, True)
    b.cap(152, 112)
    b.cap(44, 82, True)
    b.pad(256, 104, False)
    # The AAA cell that feeds the motor, in its holder.
    b.block(33, 133, 246, 61, 3)
    b.over += [rect(33, 134, 246, 59, "#2f7d31", 4, SILK, .6), rect(37, 143, 8, 41, METAL, 1.5, METAL_EDGE),
               rect(43, 156, 6, 15, LIGHT, 1.5, METAL_EDGE), rect(48, 139, 200, 49, CHIP, 5), f'<path d="M53 139 H92 V188 H53 A5 5 0 0 1 48 183 V144 A5 5 0 0 1 53 139 Z" fill="{YELLOW}"/>',
               rect(92, 139, 3, 49, YELLOW_IN), rect(48, 139, 200, 49, "none", 5, "#0c0c0c", .6),
               line("M70 156.5 V170.5 M63 163.5 H77", CHIP, 3), line("M224 163.5 H238", SILK, 3),
               line("M250 145 L256 183 L260 145 L265 183 L269 145 L273 183", METAL_EDGE, 5), line("M250 145 L256 183 L260 145 L265 183 L269 145 L273 183", LIGHT, 2.6)]
    b.cap(150, 204)
    b.cap(182, 204)
    b.cap(98, 206, False, True)
    for x in (39, 118, 197):
        b.block(x, 226, 70, 88, 2)
    b.cell(77, 268, 38, into=b.two)
    b.peg(50, 332, False)
    b.peg(262, 332, False)
    b.peg(156, 332, False)
    # Its motor, in the shell above the board.
    b.over += [line("M112 80 C96 62 118 48 128 34", RED, 2.4), line("M148 80 C120 84 108 74 128 46", BLUE, 2.4),
               rect(107, 74, 10, 9, METAL, 1, METAL_EDGE), rect(144, 76, 10, 9, METAL, 1, METAL_EDGE),
               rect(194, 37, 12, 6, METAL, 0, METAL_EDGE), rect(125, 19, 70, 42, CHIP, 4), rect(137, 19, 6, 42, DOT), rect(204, 26, 24, 28, LIGHT, 1.5, METAL_EDGE), rect(204, 40, 24, 14, METAL, 1.5)]
    b.block(100, 69, 60, 20, 3)
    return b, wall([(GB_RUMBLE, (156, 203, .945, .955))], 312, 402, posts=[(34, 42), (278, 42)])


def gb_camera():
    b = Board(312, 574, [(54, 252), (258, 252), (258, 282), (285, 282), (285, 560), (280, 565), (32, 565), (27, 560), (27, 282), (54, 282)],
              (27, 252, 285, 565), GB_FINGERS, 11)
    b.cell(98, 326, 42)
    b.square(200, 304, 42)
    b.dip(151, 280)
    b.cap(156, 340, False, True)
    b.cap(268, 300, True)
    b.cap(156, 362)
    b.block(40, 388, 232, 90, 2)
    for x, y in ((156, 498), (44, 498), (268, 498)):
        b.peg(x, y, False)
    b.pad(268, 268 + 76, False)
    ribbon = "M124 254 C122 210 138 190 136 128 H176 C174 190 190 210 188 254 Z"
    b.block(108, 246, 96, 24, 3)
    b.over += [f'<path d="{ribbon}" fill="{LIGHT}" stroke="{METAL_EDGE}" stroke-width=".9"/>']
    b.over += [line(f"M{132 + i * 8} 252 C{130 + i * 8 * .98:.1f} 210 {143 + i * 4.4:.1f} 190 {141 + i * 5} 130", METAL_RING, 1.3) for i in range(7)]
    b.over += [rect(108, 246, 96, 20, "#e9e9ec", 2, METAL_EDGE), rect(112, 257, 88, 5, CHIP, 1),
               # The lens' own board, with its sensor.
               f'<rect x="115" y="57" width="86" height="77" rx="7" fill="#000" opacity=".45" filter="url(#softer)"/>',
               rect(113, 54, 86, 77, GREEN, 6, EDGE), rect(123, 62, 66, 56, METAL, 3, METAL_EDGE), rect(135, 70, 42, 40, CHIP, 2),
               rect(142, 77, 28, 26, "#4d5b8c", 1), f'<path d="M142 77 H158 L142 92 Z" fill="#fff" opacity=".18"/>',
               *[circ(x, y, 2.2, VIA) + circ(x, y, .9, VIA_IN) for x in (118.5, 193.5) for y in (62, 90, 124)],
               rect(140, 122, 9, 4.8, CAP), rect(140, 122, 2.1, 4.8, LIGHT), rect(146.9, 122, 2.1, 4.8, LIGHT),
               rect(163, 122, 9, 4.8, CAP), rect(163, 122, 2.1, 4.8, LIGHT), rect(169.9, 122, 2.1, 4.8, LIGHT)]
    return b, wall([(CAMERA, (156, 360, .945, .965)), (HEAD, (156, 90, .91, .91))], 312, 574)


def gba_rumble(jp=False):
    b = Board(360, 280, [(28, 115), (194, 115), (194, 35), (292, 35), (292, 115), (332, 115), (332, 165), (325, 165), (325, 183), (332, 183), (332, 272),
                         (28, 272), (28, 183), (35, 183), (35, 165), (28, 165)], (28, 35, 332, 272), GBA_FINGERS, 5)
    gba_row(b, 150)
    title_small(b, 236, 55)
    b.cap(212, 92, False, True)
    b.cap(270, 94)
    b.cap(243, 104)
    b.cap(306, 126)
    b.diode(60, 124)
    b.diode(76, 124)
    b.diode(92, 124)
    b.pad(36, 123)
    b.block(198, 50, 20, 24, 3)
    b.over += motor(120, 62, 34 if jp else 42, (207, 60))
    return b, wall([(RUMBLE, (180, 140, .955, .945))], 360, 280, posts=[(34, 50), (326, 50)], squares=[(14, 166.5), (331, 166.5)])


def gyro(jp=False):
    d = -26 if jp else 0
    top, h = 174 + d, 356 + d
    b = Board(360, h, [(28, top), (64, top), (64, top - 88), (305, top - 88), (305, top), (332, top), (332, h - 7), (28, h - 7)], (28, top - 88, 332, h - 7), GBA_FINGERS, 9)
    gba_row(b, 227 + d)
    title_small(b, 220, 148 + d)
    b.peg(180, 166 + d)
    b.cap(106, 146 + d, False, True)
    b.cap(130, 170 + d)
    b.cap(280, 152 + d, True, True)
    b.cap(208, 192 + d)
    b.diode(86, 190 + d)
    b.diode(102, 190 + d)
    b.diode(118, 190 + d)
    b.pad(38, 184 + d)
    b.can(296, 196 + d, 12)
    m = 21 if jp else 28
    b.block(84, 30, 192, 60, 4)
    b.block(74, 128 + d, 14, 18, 3)
    b.over += motor(66, (74 if jp else 98), m, (80, 138 + d))
    # The gyroscope on its own little board, in its two rubber feet.
    b.over += [line(f"M209 72 C224 100 250 104 252 {126 + d}", RED, 2.2), line(f"M220 72 C234 98 258 100 262 {126 + d}", BLUE, 2.2), rect(246, 122 + d, 22, 9, METAL, 1, METAL_EDGE),
               rect(82, 34, 32, 50, CHIP, 5), rect(246, 34, 32, 50, CHIP, 5), '<rect x="92" y="47" width="182" height="33" rx="2" fill="#000" opacity=".4" filter="url(#softer)"/>',
               rect(90, 43, 180, 33, GREEN, 2, EDGE), rect(146, 30, 68, 50, METAL, 3, METAL_EDGE), rect(153, 37, 54, 36, "none", 2, METAL_RING, .7)]
    for x in (102, 118, 228, 244):
        b.over += [rect(x, 57, 9, 4.8, CAP), rect(x, 57, 2.1, 4.8, LIGHT), rect(x + 6.9, 57, 2.1, 4.8, LIGHT)]
    b.block(242, 116 + d, 30, 20, 3)
    contour, scale = (GYRO_JP, (180, 165, .955, .95)) if jp else (GYRO, (180, 178, .955, .955))
    return b, wall([(contour, scale)], 360, h, posts=[(34, top - 28), (326, top - 28)])


TOP = [(29, 51), (34, 35), (51, 24), (90, 18.5), (135, 15.4), (180, 14.4), (225, 15.4), (270, 18.5), (309, 24), (326, 35), (331, 51)]


def tall(solar):
    b = Board(360, 272, TOP + [(331, 142), (324, 142), (324, 157), (331, 157), (331, 265), (29, 265), (29, 157), (36, 157), (36, 142), (29, 142)], (29, 16, 331, 265), GBA_FINGERS, 21 if solar else 25)
    gba_row(b, 156)
    b.peg(180, 79)
    if solar:
        b.cell(276, 86, 40, 41)
        # The window's light sensor, at the cart's top edge.
        b.over += [rect(197, 13, 30, 27, CHIP, 2), rect(203, 13, 18, 15, "#e8d9a0", 1), rect(208, 16, 8, 8, "#b08a3c", 1), rect(202, 40, 4, 5, PIN), rect(210, 40, 4, 5, PIN), rect(218, 40, 4, 5, PIN)]
        b.block(197, 13, 30, 34, 3)
        b.chip_h(60, 60, 32, 44)
        title_small(b, 108, 40)
        b.crystal(108, 116)
        b.cap(46, 44)
        b.cap(116, 84, False, True)
        b.cap(140, 84)
        b.cap(196, 124)
        b.cap(212, 100, True, True)
        b.pad(38, 118)
        b.diode(62, 122)
        b.diode(78, 122)
    else:
        # The tilt sensor in its metal can.
        b.parts += [silk_box(46, 60, 104, 114), rect(52, 66, 46, 42, METAL, 3, METAL_EDGE), rect(58, 72, 34, 30, "none", 2, METAL_RING, .7), circ(63, 77, 1.8, METAL_EDGE)]
        b.block(46, 60, 58, 54, 3)
        b.can(72, 40, 12)
        title_small(b, 108, 40)
        b.square(232, 58, 42)
        b.cap(116, 84, False, True)
        b.cap(140, 84)
        b.cap(116, 110)
        b.cap(196, 124)
        b.cap(308, 62, True, True)
        b.cap(306, 100)
        b.pad(38, 126)
        b.diode(62, 126)
        b.diode(78, 126)
        b.diode(94, 126)
    return b, wall([(TALL, (180, 136, .955, .945))], 360, 272, squares=[(16, 142), (329, 142)])


ALL = {"gb_rumble": gb_rumble, "gb_camera": gb_camera, "gba_rumble": gba_rumble, "gba_rumble_jp": lambda: gba_rumble(True),
       "gba_gyro": gyro, "gba_gyro_jp": lambda: gyro(True), "gba_solar": lambda: tall(True), "gba_tilt": lambda: tall(False)}

if __name__ == "__main__":
    out = pathlib.Path(__file__).resolve().parents[2] / "assets/special"
    for name, make in ALL.items():
        board, shell = make()
        (out / f"{name}_open_board.svg").write_text(board.draw())
        (out / f"{name}_open_shell.svg").write_text(shell)
