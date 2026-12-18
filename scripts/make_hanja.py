"""Makes src/hanja.txt, the table behind 한자 변환 (F9), from the Unicode
Character Database's Unihan.zip (https://www.unicode.org/Public/UCD/latest/ucd/Unihan.zip):
the kHangul reading of each Han character.

Each line is a Hangul syllable, a tab, and the Han characters read that way:
first the 1,800 basic characters taught in school (source E), then the
other KS X 1001 ones (source 0). Others are left out: most Korean fonts
have no shape for them.

    python scripts/make_hanja.py path/to/Unihan.zip
"""
import sys
import zipfile
from pathlib import Path

z = zipfile.ZipFile(sys.argv[1])
text = z.read("Unihan_Readings.txt").decode("utf-8")
header = [l for l in text.splitlines()[:10] if l.startswith("#")]
by = {}
for line in text.splitlines():
    if "\tkHangul\t" not in line:
        continue
    code, _, value = line.split("\t")
    ch = chr(int(code[2:], 16))
    for v in value.split():
        reading, _, src = v.partition(":")
        rank = 0 if "E" in src else 1 if "0" in src else 2
        if rank == 2:
            # Outside KS X 1001: most Korean fonts have no shape for these.
            continue
        by.setdefault(reading, []).append((rank, ord(ch), ch))
out = Path(__file__).resolve().parent.parent / "src" / "hanja.txt"
with open(out, "w", encoding="utf-8", newline="\n") as f:
    f.write("# Made by scripts/make_hanja.py from Unihan_Readings.txt (kHangul).\n")
    for l in header:
        if any(w in l for w in ("Unicode Version", "©", "terms of use")):
            f.write(l + "\n")
    for reading in sorted(by):
        chars = "".join(c for _, _, c in sorted(set(by[reading])))
        f.write(f"{reading}\t{chars}\n")
print(f"wrote {out} ({len(by)} readings)")
