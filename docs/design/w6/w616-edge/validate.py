"""The Python copy of the walk against the compiled tracker: same cells and bit-identical step lengths, every line."""
import sys

from model import load, walk

bad_total = 0
for path in sys.argv[1:]:
    M, lines = load(path)
    bad = []
    for ln in lines:
        end, steps = walk(M, ln["cell"], tuple(ln["p0"]), tuple(ln["d"]))
        # the compiled walk may end with a step in the complement cell (negative id) or with the zero step of a loss
        mine = [(c, t) for c, t, _f, _o in steps]
        r = [(c, t) for c, t in ln["steps"] if c >= 0]
        if ln["fate"] == "Lost":
            r = r[:-1]
        if not (mine == r and end.startswith("Lost") == (ln["fate"] == "Lost")):
            bad.append((ln["i"], ln["kind"], end, ln["fate"], mine[-3:], r[-3:]))
    print(f"validate {path}: lines {len(lines)}, mismatching {len(bad)}")
    for b in bad[:5]:
        print("  ", b)
    bad_total += len(bad)
sys.exit(1 if bad_total else 0)
