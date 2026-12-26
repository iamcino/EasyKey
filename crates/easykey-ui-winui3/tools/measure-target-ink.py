#!/usr/bin/env python3
"""Review 10: diagnostic ink alignment in the two reviewed materials.
ROI coordinates are in the reference's DIP space. Do not treat a weak match,
100% capture, or this focused subset as the requested full 200% pixel gate.
"""
import argparse
import csv
from pathlib import Path
from PIL import Image, ImageFilter
import numpy as np

REGIONS = {
    "page0": {"Ctrl": (285,170,311,184), "Alt": (327,170,348,184), "Shift": (363,170,396,184),
              "V": (253,77,274,101), "EV": (299,77,330,101), "E": (355,77,379,101)},
    "tray": {"Ctrl": (211,54,238,67), "Alt": (253,54,276,67), "Shift": (289,54,322,67),
             "Anh-Việt": (90,159,157,178), "Tiếng Anh": (90,203,163,223)},
    "keys": {"title": (24,67,183,90), "instructions": (24,96,392,133)},
    "keys-convert": {"title": (24,67,240,90), "instructions": (24,96,342,115)},
    "convert": {"Từ": (36,65,56,82), "Sang": (466,65,503,82), "Kiểu chữ": (24,463,87,481),
                "Bỏ dấu": (728,463,779,481), "title": (390,12,470,32)},
    "reset": {"warning": (40,374,295,395), "updates": (40,424,100,442), "heading": (44,207,240,231),
              "body": (44,246,240,264), "reset": (252,294,314,311), "cancel": (344,294,385,311)},
    "file": {"heading": (44,207,310,231), "body": (44,246,278,264), "replace": (160,294,270,311),
             "add": (303,294,382,311)},
    "tray-new": {"news": (94,277,153,294), "later": (129,321,194,338), "size": (40,277,84,294)},
}


def high_pass(image, scale):
    gray = image.convert("L")
    return np.asarray(gray, dtype=np.float32) - np.asarray(
        gray.filter(ImageFilter.GaussianBlur(1.4 * scale)), dtype=np.float32
    )


def match(ref, actual, roi, scale):
    x, y, x2, y2 = (round(n * scale) for n in roi)
    a = ref[y:y2, x:x2]
    a = a - a.mean()
    a_norm = np.sqrt(np.sum(a * a))
    scores = []
    radius = 12 * scale
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            if x + dx < 0 or y + dy < 0 or x2 + dx > actual.shape[1] or y2 + dy > actual.shape[0]:
                continue
            b = actual[y+dy:y2+dy, x+dx:x2+dx]
            b = b - b.mean()
            denom = max(1e-8, a_norm * np.sqrt(np.sum(b * b)))
            scores.append((float(np.sum(a * b) / denom), dx, dy))
    score, dx, dy = max(scores)
    return dx / scale, dy / scale, score


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("captured", type=Path)
    parser.add_argument("csv", type=Path)
    args = parser.parse_args()
    rows = []
    for variant, labels in REGIONS.items():
        for kind in (0, 3):  # Sứ / Mực, exactly the review's two materials
            for theme in ("light", "dark"):
                stem = f"{kind}-{theme}-{variant}"
                ref_path = args.reference / "anh-vi" / f"{stem}.webp"
                if not ref_path.is_file():
                    continue
                for percent, scale in ((100, 1), (200, 2)):
                    actual_path = args.captured / f"{percent}-percent" / "anh-vi" / f"{stem}.png"
                    if not actual_path.is_file():
                        continue
                    with Image.open(ref_path) as reference, Image.open(actual_path) as actual:
                        expected_size = tuple(n * scale // 2 for n in reference.size)
                        if expected_size != actual.size:
                            raise ValueError(f"Actual DPI geometry mismatch: {stem}")
                        ref = high_pass(reference.resize(actual.size, Image.Resampling.LANCZOS), scale)
                        act = high_pass(actual, scale)
                    for label, roi in labels.items():
                        dx, dy, score = match(ref, act, roi, scale)
                        # A constrained correlation is a diagnostic, not an
                        # assertion for a different font or weakly matched label.
                        status = "low-correlation" if score < .55 else (
                            "within-1-DIP" if max(abs(dx), abs(dy)) <= 1 else "offset-over-1-DIP"
                        )
                        rows.append({"image":stem,"dpi":96*scale,"label":label,"dxDip":dx,
                                     "dyDip":dy,"correlation":round(score,4),"result":status})
    if not rows:
        raise RuntimeError("No actual matching reference images")
    args.csv.parent.mkdir(parents=True, exist_ok=True)
    with args.csv.open("w", encoding="utf-8-sig", newline="") as output:
        writer = csv.DictWriter(output, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    from collections import Counter
    print("Targeted ink diagnostic:", dict(Counter(row["result"] for row in rows)))
    print("Not a full-image or 200%-DPI acceptance assertion.")


if __name__ == "__main__":
    main()
