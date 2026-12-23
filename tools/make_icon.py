#!/usr/bin/env python3
"""Draws assets/easykey.ico: the V tile that the tray shows, on Windows blue.

    python tools/make_icon.py        (needs Pillow)
"""

from pathlib import Path

from PIL import Image, ImageDraw

SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
TILE = (0x00, 0x5F, 0xB8, 255)
# The V of render_letter_icon in crates/easykey2/src/tray.rs.
POINTS = ((0.29, 0.28), (0.50, 0.74), (0.71, 0.28))
SCALE = 8


def draw(size):
    n = size * SCALE
    image = Image.new("RGBA", (n, n), TILE[:3] + (0,))
    pen = ImageDraw.Draw(image)
    pen.rounded_rectangle((0, 0, n - 1, n - 1), n * 0.22, fill=TILE)
    width = n * 0.115
    points = [(x * n, y * n) for x, y in POINTS]
    pen.line(points, fill="white", width=round(width))
    for x, y in points:
        r = width / 2
        pen.ellipse((x - r, y - r, x + r, y + r), fill="white")
    return image.resize((size, size), Image.Resampling.LANCZOS)


def main():
    images = [draw(size) for size in SIZES]
    out = Path(__file__).resolve().parent.parent / "assets" / "easykey.ico"
    out.parent.mkdir(exist_ok=True)
    images[-1].save(out, sizes=[(s, s) for s in SIZES], append_images=images[:-1])
    print(f"{out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
