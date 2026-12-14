"""Paired comparison of two job outputs: census rows, bless --check text, intake table, failing tests, speed.
usage: python3 compare.py <dir of base> <dir of candidate>   (each holds census.txt, bless.txt, intake.txt, tests.summary.txt, speed.txt)"""
import os
import re
import sys
from collections import Counter, defaultdict

b, c = sys.argv[1:3]


def read(d, f):
    p = os.path.join(d, f)
    return open(p, errors="replace").read() if os.path.exists(p) else ""


# census
def rows(t):
    r = {}
    for l in t.splitlines():
        if l.startswith("#") or not l.strip():
            continue
        g, k, o, v = l.split("|", 3)
        r[(g, k, o)] = v
    return r


rb, rc = rows(read(b, "census.txt")), rows(read(c, "census.txt"))
keys = sorted(set(rb) | set(rc))
diff = [k for k in keys if rb.get(k) != rc.get(k)]
print(f"census rows: base {len(rb)}, candidate {len(rc)}; differing or one-sided keys: {len(diff)}")
by = Counter(k[0] for k in diff)
tot = Counter(k[0] for k in keys)
for g in sorted(tot):
    print(f"  {g:10} {by.get(g, 0):4d} of {tot[g]:4d}")
for k in diff:
    print("  ", "|".join(k), "|", (rb.get(k) or "-")[:40], "->", (rc.get(k) or "-")[:40])

# intake
def intake(t):
    rowsd = {}
    for l in t.splitlines():
        m = re.match(r"^(\S+)\s+(\S+)\s+(\S+)\s+(ok|FAIL\S*|\S+)\s+(.*)$", l)
        if m and "[" in l and l.rstrip().endswith("]"):
            rowsd[m.group(1)] = (m.group(3), m.group(4), re.sub(r"\s*\[[0-9.s +]*\]\s*$", "", m.group(5)))
    dig = re.search(r"table digest (\w+)", t)
    return rowsd, dig.group(1) if dig else "?"


ib, db = intake(read(b, "intake.txt"))
ic, dc = intake(read(c, "intake.txt"))
chg = [k for k in sorted(set(ib) | set(ic)) if ib.get(k) != ic.get(k)]
print(f"\nintake: rows base {len(ib)}, candidate {len(ic)}; table digest {db} -> {dc}; rows that differ (verdict, outcome or text): {len(chg)}")
for k in chg:
    print("  ", k, ib.get(k), "->", ic.get(k))

# bless
def bless(t):
    return [l.rstrip() for l in t.splitlines() if l.strip()]


bb, bc = bless(read(b, "bless.txt")), bless(read(c, "bless.txt"))
print(f"\nbless --check: {len(bb)} lines at base, {len(bc)} at candidate")
sb, sc = set(bb), set(bc)
for l in bb:
    if l not in sc:
        print("  - base only:", l[:200])
for l in bc:
    if l not in sb:
        print("  + candidate only:", l[:200])

# tests
def failed(t):
    return set(re.findall(r"^test (\S+) \.\.\. FAILED", t, re.M))


fb, fc = failed(read(b, "tests.summary.txt")), failed(read(c, "tests.summary.txt"))
print(f"\nfailing tests: base {len(fb)}, candidate {len(fc)}")
for t in sorted(fc - fb):
    print("  new failure:", t)
for t in sorted(fb - fc):
    print("  fixed:", t)

# speed
print("\nspeed (user s):")
sp = defaultdict(list)
for d, lab in ((b, "base"), (c, "cand")):
    for l in read(d, "speed.txt").splitlines():
        m = re.match(r"^(\S+) (\S+) .*user ([0-9.]+)s", l)
        if m:
            sp[(m.group(1), re.sub(r"\d+$", "", m.group(2)), lab)].append(float(m.group(3)))
for k in sorted(sp):
    print("  ", k, sp[k])
