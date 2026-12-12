#!/usr/bin/env python3
"""The Android shelf's Default wallpaper mask (assets/wallpapers/ANDROID.png).

A 2048x2048 one-channel mask like the other shelves': 255 where the line is
drawn, 0 on the ground. Line drawings of an Android handheld's things: the
robot, a gamepad, a phone, a joystick, the A/B/X/Y buttons, a play button,
a gem, a star and a heart, scattered on a staggered grid that tiles.

usage: python3 tools/android-mould/wallpaper.py [assets/wallpapers/ANDROID.png]
"""
import math
import random
import sys
from pathlib import Path

import cairocffi as cairo

SIZE = 2048
CELLS = 10          # 10 x 10 cells, so the drawing tiles
STEP = SIZE / CELLS
LINE = 6.0


def robot(c):
    # head
    c.new_sub_path(); c.arc(0, -8, 30, math.pi, 2 * math.pi); c.close_path(); c.stroke()
    for side in (-1, 1):
        c.move_to(side * 14, -32); c.line_to(side * 24, -50); c.stroke()
        c.new_sub_path(); c.arc(side * 12, -22, 3.5, 0, 2 * math.pi); c.fill()
    # body, arms, legs
    rounded(c, -30, -2, 60, 46, 8); c.stroke()
    for side in (-1, 1):
        rounded(c, side * 38 - 7, -2, 14, 36, 7); c.stroke()
        rounded(c, side * 13 - 7, 40, 14, 22, 7); c.stroke()


def gamepad(c):
    c.move_to(-46, -18)
    c.curve_to(-30, -28, 30, -28, 46, -18)
    c.curve_to(62, -8, 66, 30, 52, 36)
    c.curve_to(40, 42, 30, 22, 18, 16)
    c.line_to(-18, 16)
    c.curve_to(-30, 22, -40, 42, -52, 36)
    c.curve_to(-66, 30, -62, -8, -46, -18)
    c.close_path(); c.stroke()
    c.move_to(-36, -2); c.line_to(-20, -2); c.stroke()
    c.move_to(-28, -10); c.line_to(-28, 6); c.stroke()
    for x, y in ((26, -8), (36, 2)):
        c.new_sub_path(); c.arc(x, y, 4.5, 0, 2 * math.pi); c.fill()


def phone(c):
    rounded(c, -26, -46, 52, 92, 9); c.stroke()
    rounded(c, -18, -34, 36, 60, 3); c.stroke()
    c.move_to(-8, 36); c.line_to(8, 36); c.stroke()


def joystick(c):
    rounded(c, -34, 18, 68, 24, 8); c.stroke()
    c.move_to(0, 18); c.line_to(0, -16); c.stroke()
    c.new_sub_path(); c.arc(0, -28, 13, 0, 2 * math.pi); c.stroke()
    c.new_sub_path(); c.arc(22, 30, 4, 0, 2 * math.pi); c.fill()


def buttons(c):
    for (x, y), letter in (((0, -26), "Y"), ((-26, 0), "X"), ((26, 0), "A"), ((0, 26), "B")):
        c.new_sub_path(); c.arc(x, y, 14, 0, 2 * math.pi); c.stroke()
        c.save()
        c.select_font_face("DejaVu Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        c.set_font_size(16)
        ext = c.text_extents(letter)
        c.move_to(x - ext[2] / 2 - ext[0], y + ext[3] / 2)
        c.show_text(letter)
        c.new_path()
        c.restore()


def play(c):
    rounded(c, -34, -26, 68, 52, 14); c.stroke()
    c.move_to(-9, -13); c.line_to(15, 0); c.line_to(-9, 13); c.close_path(); c.fill()


def gem(c):
    c.move_to(-26, -10); c.line_to(-12, -26); c.line_to(12, -26); c.line_to(26, -10)
    c.line_to(0, 28); c.close_path(); c.stroke()
    c.move_to(-26, -10); c.line_to(26, -10); c.stroke()
    c.move_to(-12, -26); c.line_to(-6, -10); c.line_to(0, 28); c.line_to(6, -10); c.line_to(12, -26); c.stroke()


def star(c):
    c.move_to(0, -24)
    for i in range(1, 10):
        r = 24 if i % 2 == 0 else 10
        a = -math.pi / 2 + i * math.pi / 5
        c.line_to(r * math.cos(a), r * math.sin(a))
    c.close_path(); c.stroke()


def heart(c):
    c.move_to(0, 18)
    c.curve_to(-30, -2, -22, -30, 0, -14)
    c.curve_to(22, -30, 30, -2, 0, 18)
    c.close_path(); c.stroke()


def rounded(c, x, y, w, h, r):
    c.new_sub_path()
    c.arc(x + w - r, y + r, r, -math.pi / 2, 0)
    c.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    c.arc(x + r, y + h - r, r, math.pi / 2, math.pi)
    c.arc(x + r, y + r, r, math.pi, 3 * math.pi / 2)
    c.close_path()


BIG = [robot, gamepad, phone, joystick, buttons, play]
SMALL = [gem, star, heart]


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[2] / "assets/wallpapers/ANDROID.png"
    surface = cairo.ImageSurface(cairo.FORMAT_A8, SIZE, SIZE)
    c = cairo.Context(surface)
    c.set_line_width(LINE)
    c.set_line_cap(cairo.LINE_CAP_ROUND)
    c.set_line_join(cairo.LINE_JOIN_ROUND)
    rnd = random.Random(35)
    n = CELLS
    for row in range(n):
        for col in range(n):
            big = (row + col) % 2 == 0
            draw = BIG[(row * 4 + col // 2 * 5) % len(BIG)] if big else SMALL[(row * 2 + col) % len(SMALL)]
            x = (col + 0.5) * STEP + (STEP / 2 if row % 2 else 0) + rnd.uniform(-12, 12)
            y = (row + 0.5) * STEP + rnd.uniform(-12, 12)
            angle = rnd.uniform(-0.35, 0.35)
            scale = (1.55 if big else 1.15) * rnd.uniform(0.92, 1.08)
            # drawn again across the edges so the picture tiles
            for dx in (-SIZE, 0, SIZE):
                for dy in (-SIZE, 0, SIZE):
                    c.save()
                    c.translate(x + dx, y + dy)
                    c.rotate(angle)
                    c.scale(scale, scale)
                    c.set_line_width(LINE / scale)
                    c.new_path()
                    draw(c)
                    c.new_path()
                    c.restore()
    surface.flush()
    from PIL import Image
    data = bytes(surface.get_data())
    stride = surface.get_stride()
    img = Image.frombuffer("L", (SIZE, SIZE), data, "raw", "L", stride, 1)
    img.save(out, optimize=True)
    print("wrote", out)


if __name__ == "__main__":
    main()
