"""Draws the app icon: assets/icon.png (256 px) and assets/icon.ico.

The 뚝딱 series tile (rounded square, soft gradient) in green, with a
white sheet of paper, lines of text and an orange highlighted line.
Plain shapes only. Run: python scripts/make_icon.py  (needs Pillow)
"""
from pathlib import Path
from PIL import Image, ImageDraw

S = 1024  # drawn large, scaled down for smooth edges
root = Path(__file__).resolve().parent.parent
im = Image.new("RGBA", (S, S), (0, 0, 0, 0))

tile = Image.new("RGBA", (S, S))
td = ImageDraw.Draw(tile)
for y in range(S):
    t = y / S
    td.line([(0, y), (S, y)], fill=(int(32 + 6 * t), int(170 - 45 * t), int(120 - 30 * t), 255))
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([40, 40, S - 40, S - 40], radius=200, fill=255)
im.paste(tile, (0, 0), mask)
d = ImageDraw.Draw(im)

# The sheet, with its top-right corner folded.
x0, y0, x1, y1, f = 270, 190, 754, 834, 140
W = (255, 255, 255, 255)
d.polygon([(x0, y0), (x1 - f, y0), (x1, y0 + f), (x1, y1), (x0, y1)], fill=W)
d.polygon([(x1 - f, y0), (x1 - f, y0 + f), (x1, y0 + f)], fill=(200, 230, 218, 255))

# Lines of text; one highlighted.
G = (120, 150, 140, 255)
O = (255, 168, 60, 255)
lx = x0 + 70
for i, (y, w) in enumerate([(400, 340), (480, 300), (560, 340), (640, 220), (720, 300)]):
    if i == 2:
        d.rounded_rectangle([lx - 18, y - 30, lx + w + 18, y + 30], radius=14, fill=O)
    d.rounded_rectangle([lx, y - 13, lx + w, y + 13], radius=13, fill=G if i != 2 else (120, 80, 30, 255))
d.rounded_rectangle([lx, 280, lx + 200, 318], radius=19, fill=(40, 120, 90, 255))

out = im.resize((256, 256), Image.LANCZOS)
(root / "assets").mkdir(exist_ok=True)
out.save(root / "assets" / "icon.png")
out.save(root / "assets" / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("wrote assets/icon.png, assets/icon.ico")
