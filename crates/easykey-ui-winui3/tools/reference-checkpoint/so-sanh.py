"""So ảnh của vỏ mới với ảnh mẫu.

    pip install pillow numpy
    python so-sanh.py anh-vi thu-muc-anh-cua-doi [thu-muc-ket-qua]

Ảnh của đội là .png, cùng tên và cùng cỡ với mẫu .webp (chụp ở 200%, chỉ phần client).
Mỗi ảnh ra một dòng: phần trăm ô 8 x 8 điểm bị lệch. Ảnh kết quả đặt mẫu, bản của đội
và chỗ lệch (đỏ) cạnh nhau. Đạt: không quá 0,3% ô lệch.
"""
import pathlib
import sys

import numpy as np
from PIL import Image, ImageFilter

LIMIT = 0.3


def flat(path):
    im = Image.open(path).convert("RGBA")
    base = Image.new("RGBA", im.size, (128, 128, 128, 255))
    return Image.alpha_composite(base, im).convert("RGB")


def far(a, b):
    """Độ lệch từng điểm, bỏ qua cách làm mịn chữ và xê dịch tới 1 điểm logic."""
    soft = [np.asarray(i.filter(ImageFilter.GaussianBlur(2)), np.int16) for i in (a, b)]
    best = None
    for dy in (-2, 0, 2):
        for dx in (-2, 0, 2):
            d = np.abs(soft[0] - np.roll(soft[1], (dy, dx), (0, 1))).max(2)
            best = d if best is None else np.minimum(best, d)
    return best


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    want, got = map(pathlib.Path, sys.argv[1:3])
    out = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
    bad = 0
    for path in sorted(want.glob("*.webp")):
        other = got / (path.stem + ".png")
        if not other.exists():
            print(f"THIẾU  {path.name}")
            bad += 1
            continue
        a, b = flat(path), flat(other)
        if a.size != b.size:
            print(f"SAI CỠ {path.name}: mẫu {a.size}, của đội {b.size}")
            bad += 1
            continue
        d = far(a, b)
        h, w = (n // 8 * 8 for n in d.shape)
        cells = d[:h, :w].reshape(h // 8, 8, w // 8, 8).mean((1, 3)) > 12
        share = cells.mean() * 100
        bad += share > LIMIT
        print(f"{'ĐẠT   ' if share <= LIMIT else 'LỆCH  '} {path.name}: {share:.2f}%")
        if out:
            out.mkdir(parents=True, exist_ok=True)
            red = np.asarray(b).copy()
            red[:h, :w][cells.repeat(8, 0).repeat(8, 1)] = (230, 30, 30)
            sheet = Image.new("RGB", (a.width * 3, a.height))
            for i, im in enumerate((a, b, Image.fromarray(red))):
                sheet.paste(im, (i * a.width, 0))
            sheet.save(out / (path.stem + ".png"))
    print("Tất cả đạt." if not bad else f"{bad} ảnh chưa đạt.")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
