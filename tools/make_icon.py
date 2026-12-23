#!/usr/bin/env python3
"""Draws assets/easykey.ico: the mark of assets/mark.svg on Windows blue.

    python tools/make_icon.py        (needs Pillow)
"""

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
TOP, BOTTOM = (0x2B, 0x7F, 0xD6), (0x00, 0x50, 0xA0)
# The two strokes of assets/mark.svg, in 32nds of the tile.
LEFT, MIDDLE, RIGHT = (9, 9.2), (16, 23), (23, 9.2)
WIDTH, LEFT_INK = 4.4, 0.62
SCALE = 8


def stroke(n, a, b, width):
    ink = Image.new("L", (n, n), 0)
    pen = ImageDraw.Draw(ink)
    ends = [(x * n / 32, y * n / 32) for x, y in (a, b)]
    r = width * n / 64
    pen.line(ends, fill=255, width=round(2 * r))
    for x, y in ends:
        pen.ellipse((x - r, y - r, x + r, y + r), fill=255)
    return ink


def draw(size):
    n = size * SCALE
    down = Image.linear_gradient("L").resize((n, n))
    tile = Image.composite(
        Image.new("RGB", (n, n), BOTTOM), Image.new("RGB", (n, n), TOP), down
    )
    # Small sizes need a heavier V, and the fold only blurs it.
    small = size < 32
    width = WIDTH * (1.12 if small else 1)
    left = stroke(n, LEFT, MIDDLE, width)
    if not small:
        left = left.point(lambda v: round(v * LEFT_INK))
    ink = ImageChops.lighter(left, stroke(n, MIDDLE, RIGHT, width))
    tile.paste("white", mask=ink)
    shape = Image.new("L", (n, n), 0)
    ImageDraw.Draw(shape).rounded_rectangle((0, 0, n - 1, n - 1), n * 0.24, fill=255)
    tile.putalpha(shape)
    return tile.resize((size, size), Image.Resampling.LANCZOS)


def main():
    images = [draw(size) for size in SIZES]
    out = Path(__file__).resolve().parent.parent / "assets" / "easykey.ico"
    out.parent.mkdir(exist_ok=True)
    images[-1].save(out, sizes=[(s, s) for s in SIZES], append_images=images[:-1])
    print(f"{out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
