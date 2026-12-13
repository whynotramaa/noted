"""Cuts static instances of the local, licensed variable fonts for the desktop app.

GPUI's text stack does not reliably drive a `wght` axis, so the app loads one static file per
token weight. Input and output stay in src/fonts, which git ignores: the fonts never enter the repo.
Run: python3 scripts/build-app-fonts.py   (needs fonttools)
"""

from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.ttLib.woff2 import decompress
from fontTools.varLib.instancer import instantiateVariableFont

FONTS = Path(__file__).resolve().parent.parent / "src" / "fonts"
OUT = FONTS / "app"
FAMILIES = {
    "Matter": ("Matter-VF.woff2", [400, 500, 600, 700, 800]),
    "Season Mix": ("Season-VF.woff2", [400, 500, 600, 700]),
}
NAMES = {400: "Regular", 500: "Medium", 600: "SemiBold", 700: "Bold", 800: "ExtraBold"}


def main() -> None:
    OUT.mkdir(exist_ok=True)
    for family, (src, weights) in FAMILIES.items():
        path = FONTS / src
        if not path.exists():
            print(f"skip {family}: {path} missing")
            continue
        ttf = OUT / (path.stem + ".ttf")
        decompress(str(path), str(ttf))
        for w in weights:
            font = instantiateVariableFont(TTFont(ttf), {"wght": w}, updateFontNames=False)
            sub = NAMES[w]
            name = font["name"]
            name.removeNames(nameID=16)
            name.removeNames(nameID=17)
            for nid, value in {1: family, 2: "Regular", 4: f"{family} {sub}", 6: f"{family.replace(' ', '')}-{sub}"}.items():
                name.setName(value, nid, 3, 1, 0x409)
                name.setName(value, nid, 1, 0, 0)
            name.setName(family, 16, 3, 1, 0x409)
            name.setName(sub, 17, 3, 1, 0x409)
            font["OS/2"].usWeightClass = w
            font["OS/2"].fsSelection = (font["OS/2"].fsSelection & ~0b1100001) | (0b1000000 if w == 400 else 0)
            font["head"].macStyle = 1 if w >= 700 else 0
            dest = OUT / f"{family.replace(' ', '')}-{sub}.ttf"
            font.save(dest)
            print(dest.name)
        ttf.unlink()


if __name__ == "__main__":
    main()
