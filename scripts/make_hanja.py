"""Makes the tables behind 한자 변환 (한자 키, F9):

  data/hanja.txt         one line per letter: Hangul reading, Han character,
                         meaning (훈음, e.g. "배울 학"), commonest first
  data/hanja_words.txt.gz one line per word: Hangul, then its Han spellings
                         run together (each as long as the word)

from two sources:

  Unihan.zip  the Unicode Character Database
              (https://www.unicode.org/Public/UCD/latest/ucd/Unihan.zip):
              which characters are in KS X 1001 and so in Korean fonts
              (kHangul sources E and 0), and their readings.
  hanja.txt   libhangul's dictionary
              (https://raw.githubusercontent.com/libhangul/libhangul/main/data/hanja/hanja.txt,
              BSD-3-Clause, see THIRD_PARTY_NOTICES.md): meanings, the order
              of candidates, and words.

    python scripts/make_hanja.py path/to/Unihan.zip path/to/hanja.txt
"""
import gzip
import sys
import zipfile
from collections import defaultdict
from pathlib import Path

unihan, libhangul = sys.argv[1], sys.argv[2]
src = Path(__file__).resolve().parent.parent / "data"

# Characters Korean fonts have, with their readings (Unihan).
readings = defaultdict(list)  # reading -> [(rank, char)]
known = set()
text = zipfile.ZipFile(unihan).read("Unihan_Readings.txt").decode("utf-8")
for line in text.splitlines():
    if "\tkHangul\t" not in line:
        continue
    code, _, value = line.split("\t")
    ch = chr(int(code[2:], 16))
    for v in value.split():
        reading, _, source = v.partition(":")
        if "E" in source or "0" in source:
            readings[reading].append((0 if "E" in source else 1, ch))
            known.add(ch)

is_hangul = lambda c: "가" <= c <= "힣"
singles = defaultdict(list)  # reading -> [(char, meaning)] in libhangul's order
words = defaultdict(list)  # hangul word -> [hanja word]
for line in open(libhangul, encoding="utf-8"):
    line = line.rstrip("\n")
    if not line or line.startswith("#"):
        continue
    parts = line.split(":")
    if len(parts) < 2:
        continue
    hangul, hanja, meaning = parts[0], parts[1], parts[2] if len(parts) > 2 else ""
    if len(hangul) == 1 and len(hanja) == 1:
        if hanja in known and is_hangul(hangul) and hanja not in [c for c, _ in singles[hangul]]:
            singles[hangul].append((hanja, meaning.strip()))
    elif len(hangul) == len(hanja) > 1 and all(map(is_hangul, hangul)) and all(c in known for c in hanja):
        if hanja not in words[hangul]:
            words[hangul].append(hanja)

# Characters Unihan reads a way libhangul does not list go last.
for reading, chars in readings.items():
    have = {c for c, _ in singles[reading]}
    for _, c in sorted(chars):
        if c not in have:
            singles[reading].append((c, ""))

with open(src / "hanja.txt", "w", encoding="utf-8", newline="\n") as f:
    f.write("# Made by scripts/make_hanja.py from Unicode Unihan (kHangul) and libhangul's hanja.txt.\n")
    f.write("# See THIRD_PARTY_NOTICES.md.\n")
    for reading in sorted(singles):
        for c, meaning in singles[reading]:
            f.write(f"{reading}\t{c}\t{meaning}\n")

body = "".join(f"{w}\t{''.join(v)}\n" for w, v in sorted(words.items()))
with open(src / "hanja_words.txt.gz", "wb") as f:
    f.write(gzip.compress(body.encode("utf-8"), 9, mtime=0))
print(f"{sum(map(len, singles.values()))} letters, {len(words)} words")
