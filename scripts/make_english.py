"""Makes data/en_ko.txt.gz, the table behind turning an English word into
Korean (and then 한자) with the 한자 key: one line per English word, then the
Korean words for it, best first, tab-separated.

From kengdic (https://github.com/garfieldnate/kengdic, kengdic.tsv; MPL 2.0
or LGPL 2.0 or later, see THIRD_PARTY_NOTICES.md). Only single Hangul words
are kept; words with a learner level (common ones) and entries whose whole
gloss is the English word come first.

    python scripts/make_english.py path/to/kengdic.tsv
"""
import csv
import gzip
import re
import sys
from collections import defaultdict
from pathlib import Path

rows = csv.DictReader(open(sys.argv[1], encoding="utf-8", newline=""), delimiter="\t")
is_hangul = lambda c: "가" <= c <= "힣"
best = defaultdict(dict)  # english -> {korean: score}
for i, r in enumerate(rows):
    ko, gloss = (r["surface"] or "").strip(), (r["gloss"] or "").strip()
    if not ko or not gloss or not all(map(is_hangul, ko)) or len(ko) > 8:
        continue
    if len(ko) > 2 and ko[-1] in "를을":
        # A word with its object marker ("떼를"), not a word.
        continue
    items = [re.sub(r"\s+", " ", x).strip().lower() for x in re.split(r"[,;]", gloss)]
    items = [re.sub(r"^(to|a|an|the) ", "", x) for x in items]
    common = 0 if r["level"] else 2
    for k, item in enumerate(items):
        if not item or not re.fullmatch(r"[a-z][a-z' -]*", item) or item.count(" ") > 2:
            continue
        score = common + (0 if len(items) == 1 else 1) + min(k, 3) * 0.1 + i * 1e-7
        old = best[item].get(ko)
        if old is None or score < old:
            best[item][ko] = score

lines = []
for en in sorted(best):
    kos = sorted(best[en], key=best[en].get)[:12]
    lines.append(en + "\t" + "\t".join(kos) + "\n")
out = Path(__file__).resolve().parent.parent / "data" / "en_ko.txt.gz"
with open(out, "wb") as f:
    f.write(gzip.compress("".join(lines).encode("utf-8"), 9, mtime=0))
print(f"wrote {out}: {len(lines)} English words")
