"""Builds the app icon: assets/icon.png (256 px) and assets/icon.ico.

The picture is assets/icon-source.png (1024 px, transparent outside the
tile): the green 뚝딱 series tile, a sheet of paper with an orange
highlighted line, and the series hammer tapping its corner. It was made
with an image model (ChatGPT). To change the icon, replace that file and
run this again.  Run: python scripts/make_icon.py  (needs Pillow)
"""
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parent.parent
src = Image.open(root / "assets" / "icon-source.png").convert("RGBA")

out = src.resize((256, 256), Image.LANCZOS)
out.save(root / "assets" / "icon.png", optimize=True)
out.save(root / "assets" / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("wrote assets/icon.png, assets/icon.ico")
