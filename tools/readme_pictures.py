#!/usr/bin/env python3
"""Draw the pictures of the README into docs/images. Needs Windows and Pillow.

The installer is always Classic. The theme of the other windows is the one
that their test names: Christmas now, another one after the season.
"""

import os
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "images"
TESTS = {
    "easykey-setup": ("render", "the_window_of_the_readme"),
    "easykey2": ("pictures", "the_windows_of_the_readme"),
}


def draw(folder: Path) -> None:
    env = os.environ | {"EASYKEY_README": str(folder)}
    for package, (file, test) in TESTS.items():
        subprocess.run(
            ["cargo", "test", "-p", package, "--test", file, "--", "--exact", test],
            cwd=ROOT,
            env=env,
            check=True,
        )


def with_shadow(size: tuple[int, int], parts: list[tuple[Image.Image, int, int]]) -> Image.Image:
    sheet = Image.new("RGBA", size)
    for picture, x, y in parts:
        shadow = Image.new("RGBA", size)
        shade = Image.new("RGBA", picture.size, (10, 20, 35, 255))
        shade.putalpha(picture.getchannel("A").point(lambda a: a * 34 // 100))
        shadow.paste(shade, (x, y + 18))
        sheet.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(22)))
        sheet.alpha_composite(picture, (x, y))
    return sheet


def save(picture: Image.Image, name: str) -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    path = OUT / f"{name}.webp"
    picture.save(path, quality=88, method=6)
    print(f"{path.relative_to(ROOT)}: {path.stat().st_size // 1024} KB")


def main() -> None:
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        draw(folder)
        for look in ("light", "dark"):
            for language in ("vi", "en"):
                name = f"{look}-{language}"
                picture = lambda part: Image.open(folder / f"{part}-{name}.png").convert("RGBA")
                setup = picture("setup")
                size = (setup.width + 120, setup.height + 110)
                save(with_shadow(size, [(setup, 60, 40)]), f"setup-{name}")
                window, tray = picture("window"), picture("tray")
                tray = tray.crop(tray.getbbox())
                width = window.width + tray.width + 40 + 120
                height = window.height + 110
                parts = [
                    (window, 60, 40),
                    (tray, 60 + window.width + 40, 40 + (window.height - tray.height) // 2),
                ]
                save(with_shadow((width, height), parts), f"windows-{name}")


if __name__ == "__main__":
    main()
