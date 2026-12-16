# Generates the EasyKey app icon: a white V on a squircle tile in the default accent blue,
# lit like a macOS icon (a soft sheen at the top, a thin light rim, a shadow under the V).
# The tile is the squircle Yeager uses, so the two apps read as one family.
# The tray icon is drawn at run time in the current accent, see TrayGlyph.cpp.
# Usage: python tools/make_icons.py [out_dir]  (needs Pillow and numpy)
# Writes icon.ico (copy it to Sources/EasyKey/win32/EasyKey/EasyKey), easykey.png (copy it to
# docs/images and docs/website/assets) and preview.png, every size on a light and a dark strip.
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT = sys.argv[1] if len(sys.argv) > 1 else '.'

# the default accent: lighter at the top of the tile, deeper at the bottom
TOP, BOTTOM = (0x4A, 0x9B, 0xF5), (0x0A, 0x5C, 0xD0)

# the top-right corner of a squircle in a 512 box (Yeager's tile), mirrored round the tile
QUARTER = [(346.0, 16.0), (405.2, 16.3), (424.0, 17.2), (437.5, 18.6), (448.1, 20.7), (457.0, 23.4), (464.6, 26.7),
           (471.0, 30.7), (476.6, 35.4), (481.3, 41.0), (485.3, 47.4), (488.6, 55.0), (491.3, 63.9), (493.4, 74.5),
           (494.8, 88.0), (495.7, 106.8), (496.0, 166.0)]


def squircle(scale, inset=0.0):
    c = 256.0
    k = (c - 16 - inset) / (c - 16)
    pts = []
    for sx, sy, rev in ((1, 1, False), (1, -1, True), (-1, -1, False), (-1, 1, True)):
        for x, y in (QUARTER[::-1] if rev else QUARTER):
            pts.append(((c + sx * (x - c) * k) * scale, (c + sy * (y - c) * k) * scale))
    return pts


def vertical(n, top, bottom):
    t = np.linspace(0, 1, n)[:, None, None]
    col = np.array(top, float) * (1 - t) + np.array(bottom, float) * t
    return np.broadcast_to(col, (n, n, 3)) / 255.0


def mask_of(n, draw):
    m = Image.new('L', (n, n), 0)
    draw(ImageDraw.Draw(m))
    return np.asarray(m, float) / 255.0


def v_mask(n, small):
    # the V in a 512 box: round caps and a round foot, heavier at small sizes
    if small:
        pts, w = [(136, 156), (256, 366), (376, 156)], 96
    else:
        pts, w = [(152, 166), (256, 352), (360, 166)], 68
    s = n / 512.0

    def draw(d):
        p = [(x * s, y * s) for x, y in pts]
        d.line(p, fill=255, width=int(round(w * s)), joint='curve')
        r = w * s / 2
        for x, y in p:
            d.ellipse((x - r, y - r, x + r, y + r), fill=255)
    return mask_of(n, draw)


def app(size):
    small = size <= 24
    ss = max(8, 1024 // size)
    n = size * ss
    s = n / 512.0
    tile = mask_of(n, lambda d: d.polygon(squircle(s), fill=255))
    rgb = vertical(n, TOP, BOTTOM).copy()
    if not small:
        # sheen: a soft light from the top edge
        yy, xx = np.mgrid[0:n, 0:n] / s
        sheen = np.clip(1 - np.hypot(xx - 256, yy - 16) / 420, 0, 1) * 0.16
        rgb = rgb + (1 - rgb) * sheen[..., None]
    v = v_mask(n, small)
    if not small:
        # shadow under the V, kept inside the tile
        img = Image.fromarray((v * 255).astype(np.uint8))
        shadow = np.asarray(img.filter(ImageFilter.GaussianBlur(10 * s)), float) / 255.0
        shadow = np.roll(shadow, int(round(8 * s)), axis=0) * 0.38
        rgb = rgb * (1 - shadow[..., None]) + np.array((0x04, 0x22, 0x5C)) / 255.0 * shadow[..., None]
    # the V: white at the top, a touch of blue at the foot
    glyph = vertical(n, (255, 255, 255), (0xE4, 0xEE, 0xFF))
    rgb = rgb * (1 - v[..., None]) + glyph * v[..., None]
    if not small:
        # thin light rim along the edge
        inner = mask_of(n, lambda d: d.polygon(squircle(s, inset=3.0), fill=255))
        rim = np.clip(tile - inner, 0, 1) * 0.22
        rgb = rgb + (1 - rgb) * rim[..., None]
    out = np.dstack([np.clip(rgb, 0, 1), tile]) * 255
    im = Image.fromarray(out.round().astype(np.uint8), 'RGBA')
    return im.resize((size, size), Image.LANCZOS)


SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = {n: app(n) for n in SIZES}
# pass every size so Windows gets a native frame at each DPI instead of a scaled one
frames[256].save(f'{OUT}/icon.ico', format='ICO', sizes=[(n, n) for n in SIZES],
                 append_images=[frames[n] for n in SIZES[:-1]])
frames[256].save(f'{OUT}/easykey.png', optimize=True)

sheet = Image.new('RGBA', (760, 360), (0, 0, 0, 0))
for row, bg in enumerate(((0xF3, 0xF3, 0xF3, 255), (0x20, 0x20, 0x20, 255))):
    ImageDraw.Draw(sheet).rectangle((0, row * 180, 760, row * 180 + 180), fill=bg)
    x = 16
    for n in (128, 64, 48, 32, 24, 20, 16):
        sheet.alpha_composite(frames[n], (x, row * 180 + 90 - n // 2))
        x += n + 24
sheet.save(f'{OUT}/preview.png')
