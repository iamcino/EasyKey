"""Rasterize the resting Cino UI Glyphs/Fluent paths at 4x from the pinned source.
Requires Inkscape and Pillow. Usage: python material_icons.py PATH_TO_CINO_UI
No screenshot assets are used. MaterialIcon's hover/press animation remains native work.
"""
import json
import pathlib
import re
import subprocess
import sys
import tempfile
from PIL import Image

kit = pathlib.Path(sys.argv[1])
dest = pathlib.Path(__file__).resolve().parents[1] / "src/ui/components"
out = dest / "icons"
out.mkdir(exist_ok=True)
names = ["keyboard", "edit", "letters", "bolt", "convert", "settings", "words", "apps", "appearance", "power", "info", "trash", "chevron-left", "chevron-right", "chevron-down", "checkmark", "minimize", "close", "list-delete", "list-delete-danger", "convert-swap"]
materials = ["porcelain", "glass", "paper", "ink", "christmas", "tet", "cinder"]
glyphs = (kit / "ui/glyphs.slint").read_text()
fluent = (kit / "ui/fluent.slint").read_text()
chrome = (kit / "ui/chrome.slint").read_text()
caption_paths = {"minimize": "M 0 5 L 10 5", "close": "M 0 0 L 10 10 M 10 0 L 0 10"}
assert all(p in chrome for p in caption_paths.values())
svg_parts = []
files = []
for kind in materials:
    for dark in [False, True]:
        light = "dark" if dark else "light"
        colors = json.loads((kit / "themes" / kind / "theme.json").read_text())["colours"][light]
        words = colors.get("words", "#f49648" if dark else "#b8380a")
        ink, ink2 = colors["ink"], colors["ink2"]
        for name in names:
            def path(d, fill="none", stroke="none", width=0, opacity=1, transform=""):
                return (f'<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{width}" '
                        f'opacity="{opacity}" stroke-linejoin="round" stroke-linecap="round" transform="{transform}"/>') if d else ""
            if name in caption_paths:
                p = path(caption_paths[name], stroke=ink, width=1, transform="translate(5 5)")
            elif name == "convert-swap":
                # Convert window uses its own one-colour exchange arrows, not the settings row glyph.
                convert=(dest.parents[3]/"easykey2/ui/convert.slint").read_text()
                body=re.search(r'glyph: \{ body: "(M4 7h12[^"]*)" \}',convert)[1]
                p=path(body,stroke=ink,width=1.6)
            elif name in ("list-delete", "list-delete-danger"):
                # List rows use Fluent.delete, not the decorative material trash glyph.
                line = next(x for x in fluent.splitlines() if "> delete:" in x)
                danger = "#ff7d6a" if dark else "#b40000" # OKLCH danger lightness clamp
                p = path(re.search(r'glyph: "([^"]*)"', line)[1], fill=danger if name.endswith("danger") else ink2)
            elif name.startswith("chevron") or name == "checkmark":
                line = next(x for x in fluent.splitlines() if f"> {name}:" in x)
                p = path(re.search(r'glyph: "([^"]*)"', line)[1], fill=words if name == "checkmark" else ink2)
            else:
                line = next(x for x in glyphs.splitlines() if f"> {name}:" in x)
                data = dict(re.findall(r'(body|piece|shape): "([^"]*)"', line))
                body, piece, shape = (data.get(k, "") for k in ["body", "piece", "shape"])
                thin = {"paper": 1.9, "christmas": 2.1, "glass": 1.9}.get(kind, 1.6)
                thick = {"porcelain": 2.7, "cinder": 2.2}.get(kind, 2.8)
                p = ""
                if kind in ["paper", "cinder"]:
                    p += path(piece, stroke="#5a2414" if kind == "paper" else words, width=thick + (0.2 if kind == "paper" else 1.4), opacity=0.35 if kind == "paper" else .26, transform="translate(.35 .55)" if kind == "paper" else "")
                if kind == "glass":
                    p += path(body, fill=ink2, opacity=.10)
                p += path(body, stroke=ink2, width=thin, opacity=.86 if kind == "glass" else 1)
                if kind == "ink":
                    p += path(body, stroke=ink2, width=1, opacity=.55, transform="translate(.42 .42)")
                p += path(piece, stroke=words, width=thick, opacity=.88 if kind == "glass" else 1)
                p += path(shape, fill=words, opacity=.88 if kind == "glass" else 1)
                if kind != "ink":
                    p += path(piece, stroke=("#7a1a0c" if dark else "#e9b65a") if kind == "tet" else "#ffffff", width=.9 if kind == "cinder" else .6, opacity=.35 if kind == "paper" else .78, transform="" if kind in ["cinder","christmas","tet"] else "translate(-.55 -.6)")
            i = len(files)
            svg_parts.append(f'<svg x="{i%11*80}" y="{i//11*80}" width="80" height="80" viewBox="0 0 20 20">{p}</svg>')
            files.append((kind, dark, name, f"{kind}-{light}-{name}.png"))
with tempfile.TemporaryDirectory() as tmp:
    source = pathlib.Path(tmp) / "sheet.svg"
    image = pathlib.Path(tmp) / "sheet.png"
    source.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="880" height="{(len(files)+10)//11*80}">' + "".join(svg_parts) + "</svg>")
    subprocess.run(["inkscape",str(source),"--export-filename="+str(image)],check=True)
    sheet = Image.open(image).convert("RGBA")
    for i,(_, _, _, f) in enumerate(files):
        x,y=i%11*80,i//11*80
        sheet.crop((x,y,x+80,y+80)).save(out/f,optimize=True)
    valid = {f for _,_,_,f in files}
    for old in out.glob("*.png"):
        if old.name not in valid: old.unlink()
source = ["// Generated by tools/material_icons.py from pinned Cino UI.","use cino_ui::draw::material::Kind;","pub(super) fn bytes(kind:Kind,dark:bool,name:&str)->Option<&'static [u8]> {","    Some(match (kind,dark,name) {"]
for kind,dark,name,file in files:
    source.append(f'        (Kind::{kind.title()}, {str(dark).lower()}, "{name}") => include_bytes!("icons/{file}"),')
source.extend(["        _ => return None,", "    })", "}"])
(dest/"icon_assets.rs").write_text("\n".join(source)+"\n")
