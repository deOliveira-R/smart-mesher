"""Reads the probe files of the base, a and b (s1_probe.rs) and prints the size-field change and the error against the analytic field.
usage: python3 probe_stats.py base.txt a.txt b.txt"""
import sys
from collections import defaultdict


def load(p):
    rows = []
    for l in open(p):
        t = l.split()
        rows.append((t[0], float(t[1]), float(t[3]), float(t[4]), float(t[5])))  # rim, offset, z, h, want
    return rows


base, a, b = (load(p) for p in sys.argv[1:4])
assert len(base) == len(a) == len(b)
print("points", len(base))


def rel(x, y):
    return abs(x - y) / y


# 1. change of the field against the base, relative, by band
bands = [("rim (|off| <= 1e-5)", lambda o: abs(o) <= 1e-5), ("band (1e-5 < |off| <= 6.4e-5)", lambda o: 1e-5 < abs(o) <= 6.4e-5),
         ("near (6.4e-5 < |off| <= 4e-4)", lambda o: 6.4e-5 < abs(o) <= 4e-4), ("far (|off| > 4e-4)", lambda o: abs(o) > 4e-4)]
for name, other in (("a (snap)", a), ("b (exact)", b)):
    print(f"\nchange of the field, {name} against the base (relative)")
    print(f"{'set':32} {'n':>7} {'moved':>7} {'max':>10} {'mean over moved':>16} {'mean over all':>14}")
    for bn, pred in bands:
        d = [rel(o[3], p[3]) for p, o in zip(base, other) if pred(p[1])]
        mv = [x for x in d if x > 0]
        print(f"{bn:32} {len(d):7d} {len(mv):7d} {max(d):10.2e} {(sum(mv) / len(mv) if mv else 0):16.2e} {sum(d) / len(d):14.2e}")
    d = [rel(o[3], p[3]) for p, o in zip(base, other)]
    print(f"{'all':32} {len(d):7d} {sum(1 for x in d if x > 0):7d} {max(d):10.2e}")
    ab = [abs(o[3] - p[3]) for p, o in zip(base, other)]
    print(f"max absolute change {max(ab):.2e} cm; mean over moved {sum(ab) / max(1, sum(1 for x in ab if x > 0)):.2e} cm (cap is 0.0336 cm)")

# 2. error against the analytic field
print("\nerror against the analytic field cap + grade * distance to the true face (relative)")
print(f"{'set':32} {'base max':>10} {'base mean':>10} {'a max':>10} {'a mean':>10} {'b max':>10} {'b mean':>10}")
for bn, pred in bands + [("all", lambda o: True)]:
    cells = []
    for rows in (base, a, b):
        e = [rel(r[3], r[4]) for r in rows if pred(r[1])]
        cells += [max(e), sum(e) / len(e)]
    print(f"{bn:32} " + " ".join(f"{c:10.2e}" for c in cells))

# 3. sawtooth: spread of the field along the rim (offset 0, z 0): max - min over the 2048 angles, per rim
print("\nvalue spread along the rim (z = 0, offset 0): min, max, max-min relative")
for tag, rows in (("base", base), ("a", a), ("b", b)):
    for rim in ("out", "in"):
        v = [r[3] for r in rows if r[0] == rim and r[1] == 0.0 and r[2] == 0.0]
        print(f"{tag:5} {rim:4} min {min(v):.10f} max {max(v):.10f} spread {(max(v) - min(v)) / max(v):.2e}")
