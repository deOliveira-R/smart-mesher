#!/usr/bin/env python3
"""NxN sub-lattice of the corpus deck `beavrs-assembly` (same universes, pitch, 460 cm axial stack).

usage: gen_deck.py CORPUS_DECK_DIR OUT_DIR N

The universes are the window of the real 17x17 lattice that starts at row 2, column 2 (so guide
tubes 27 and the instrument tube 33 appear in about the real proportion); N = 17 gives the deck
unchanged. The bounding x/y planes (+-10.70864) are replaced by +-N*pitch/2. Pure text: no OpenMC.
"""
import os, re, shutil, sys

PITCH = 1.25984
src, out, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
g = open(os.path.join(src, "geometry.xml")).read()
m = re.search(r"<universes>(.*?)</universes>", g, re.S)
rows = [r.split() for r in m.group(1).strip().splitlines()]
assert len(rows) == 17 and all(len(r) == 17 for r in rows)
if n != 17:
    r0 = c0 = 2 if n <= 13 else 0
    win = [r[c0:c0 + n] for r in rows[r0:r0 + n]]
    if not any("33" in r for r in win):
        win[n // 2][n // 2] = "33"  # a root universe must use the instrument tube too
    half = round(n * PITCH / 2, 6)
    g = g.replace("<dimension>17 17</dimension>", f"<dimension>{n} {n}</dimension>")
    g = re.sub(r"<lower_left>[^<]*</lower_left>", f"<lower_left>{-half!r} {-half!r}</lower_left>", g)
    g = re.sub(r"<universes>.*?</universes>", "<universes>\n" + "\n".join(" ".join(r) for r in win) + "\n</universes>", g, flags=re.S)
    g = g.replace('coeffs="-10.70864"', f'coeffs="{-half!r}"').replace('coeffs="10.70864"', f'coeffs="{half!r}"')
os.makedirs(out, exist_ok=True)
open(os.path.join(out, "geometry.xml"), "w").write(g)
shutil.copy(os.path.join(src, "materials.xml"), os.path.join(out, "materials.xml"))
print("wrote", out, n)
