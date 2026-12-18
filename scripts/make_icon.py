"""Draws the 뚝딱 app icons: assets/icon.png (256 px) and assets/icon.ico for
뚝딱문서, and the whole family in assets/brand/. The same script lives in
ttukttak-cad (with its Store logos too); keep the two alike.

Every 뚝딱 program uses the same icon: a rounded square in one solid
colour, the brand mark in white, and below it the program's three-letter
code. The brand mark is the letter ㄸ (from 뚝딱) in thick rounded strokes,
tilted as if knocking, with three short impact lines: the "딱!" (left
out at 16 and 24 px, where they would only blur).
Only the colour and the code change from program to program: add a line
to PROGRAMS to make a new one.

At 16, 24 and 32 px the code cannot be read, so those sizes show the mark
alone, larger.

Run: python scripts/make_icon.py  (needs Pillow)
"""
import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
# The program code is set in 뚝딱체 Black (the series' own typeface, from
# ttukttak-font), cut down to A-Z, 0-9 and space. SIL Open Font License:
# assets/brand/fonts/OFL.txt.
FONT = ROOT / "assets" / "brand" / "fonts" / "Ttukttak-Black-icon.ttf"
S = 1024  # design size; everything is drawn 4x and scaled down
SS = 4

# name: (tile colour, code or None)
PROGRAMS = {
    "ttukttak": ((24, 184, 78), None),  # the brand itself
    "doc": ((16, 98, 245), "DOC"),
    "cad": ((112, 44, 214), "CAD"),
}
THIS_PROGRAM = "doc"  # what assets/icon.png and icon.ico show
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
SMALL = 32  # this size and below: mark only

TILE_INSET, TILE_RADIUS = 40, 200


def mark_mask(size, lines=True):
    """The ㄸ with its impact lines, white on black, fitted into `size` px."""
    n = 1400 * SS // 2  # working canvas; the glyph sits on a 1000 grid inside it
    m = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(m)
    u = n / 1400
    o = 200  # margin around the 1000 grid
    w = 150  # stroke width
    r = w * 0.42  # corner rounding

    def bar(x0, y0, x1, y1):
        d.rounded_rectangle([(x0 + o) * u, (y0 + o) * u, (x1 + o) * u, (y1 + o) * u], radius=r * u, fill=255)

    # ㄸ = two ㄷ under one top bar, set in a 700 x 520 box.
    left, top, right, bottom = 150, 240, 850, 760
    mid = 470  # where the second ㄷ starts
    bar(left, top, right, top + w)                  # top bar, shared
    bar(left, top, left + w, bottom)                # first ㄷ, stem
    bar(left, bottom - w, mid - 40, bottom)         # first ㄷ, foot
    bar(mid, top, mid + w, bottom)                  # second ㄷ, stem
    bar(mid, bottom - w, right, bottom)             # second ㄷ, foot

    # "딱!": three short strokes fanning out from the end of the top bar.
    ox, oy = right + o + 10, top + o + w * 0.5
    lw = 64
    for deg in ((-62, -22, 18) if lines else ()):
        a = math.radians(deg)
        x0, y0 = ox + 95 * math.cos(a), oy + 95 * math.sin(a)
        x1, y1 = ox + 200 * math.cos(a), oy + 200 * math.sin(a)
        d.line([(x0 * u, y0 * u), (x1 * u, y1 * u)], fill=255, width=int(lw * u))
        for x, y in ((x0, y0), (x1, y1)):
            d.ellipse([(x - lw / 2) * u, (y - lw / 2) * u, (x + lw / 2) * u, (y + lw / 2) * u], fill=255)

    # Tilt it, as if knocking down to the left; then fit it, centred.
    m = m.rotate(14, resample=Image.BICUBIC, center=(n / 2, n / 2))
    m = m.crop(m.getbbox())
    k = size * SS / max(m.size)
    m = m.resize((max(1, round(m.width * k)), max(1, round(m.height * k))), Image.LANCZOS)
    sq = Image.new("L", (size * SS, size * SS), 0)
    sq.paste(m, ((sq.width - m.width) // 2, (sq.height - m.height) // 2))
    return sq.resize((size, size), Image.LANCZOS)


def icon(colour, code, size):
    n = size * SS
    tile = Image.new("L", (n, n), 0)
    k = n / S
    ImageDraw.Draw(tile).rounded_rectangle(
        [TILE_INSET * k, TILE_INSET * k, n - TILE_INSET * k, n - TILE_INSET * k],
        radius=TILE_RADIUS * k, fill=255)
    tile = tile.resize((size, size), Image.LANCZOS)
    out = Image.new("RGBA", (size, size), colour + (0,))
    out.putalpha(tile)

    white = Image.new("RGBA", (size, size), (255, 255, 255, 255))
    if code and size > SMALL:
        ms = int(size * 0.56)
        mark = mark_mask(ms)
        layer = Image.new("L", (size, size), 0)
        layer.paste(mark, ((size - ms) // 2, int(size * 0.13)))
        out.paste(white, (0, 0), layer)
        big = Image.new("L", (n, n), 0)
        f = ImageFont.truetype(str(FONT), int(n * 0.17))
        dd = ImageDraw.Draw(big)
        b = dd.textbbox((0, 0), code, font=f)
        dd.text((n / 2 - (b[0] + b[2]) / 2, n * 0.755 - (b[1] + b[3]) / 2), code, font=f, fill=255)
        out.paste(white, (0, 0), big.resize((size, size), Image.LANCZOS))
    else:
        ms = int(size * 0.74)
        mark = mark_mask(ms, lines=size > 24)  # at 16 and 24 px the lines are only noise
        layer = Image.new("L", (size, size), 0)
        layer.paste(mark, ((size - ms) // 2, (size - ms) // 2))
        out.paste(white, (0, 0), layer)
    return out


def main():
    brand = ROOT / "assets" / "brand"
    brand.mkdir(parents=True, exist_ok=True)
    for name, (colour, code) in PROGRAMS.items():
        icon(colour, code, 1024).save(brand / f"{name}.png", optimize=True)
        imgs = [icon(colour, code, s) for s in ICO_SIZES]
        imgs[-1].save(brand / f"{name}.ico", sizes=[(s, s) for s in ICO_SIZES], append_images=imgs[:-1])
    colour, code = PROGRAMS[THIS_PROGRAM]
    icon(colour, code, 256).save(ROOT / "assets" / "icon.png", optimize=True)
    imgs = [icon(colour, code, s) for s in ICO_SIZES]
    imgs[-1].save(ROOT / "assets" / "icon.ico", sizes=[(s, s) for s in ICO_SIZES], append_images=imgs[:-1])
    print("wrote assets/icon.png, assets/icon.ico, assets/brand/")


if __name__ == "__main__":
    main()
