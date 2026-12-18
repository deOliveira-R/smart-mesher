#!/usr/bin/env python3
"""Recount the closure of 12.2 from levels-mini.json and pieces-mini.csv with an explicit tie rule.
Usage: python3 -I recount.py [goal]. Prints layers and cells added against today's solved counts, per rule."""
import json, csv, math, sys, os
HERE = os.path.dirname(os.path.abspath(__file__))
goal = float(sys.argv[1]) if len(sys.argv) > 1 else 10.0
d = json.load(open(os.path.join(HERE, 'levels-mini.json')))['pieces']
rows = list(csv.DictReader(open(os.path.join(HERE, 'pieces-mini.csv'))))
assert [r['volume'] for r in rows] == [p['target'] for p in d]
zs = sorted({z for p in d for c in p['columns'] for z in c['heights']})
reps = []
for z in zs:
    if not reps or z - reps[-1] > 1e-6: reps.append(z)
import bisect
idx = lambda z: bisect.bisect_left(reps, z - 1e-6)
def count(length, mode):
    x = length / goal
    if mode == 'down': n = math.floor(x + 0.5 - 1e-9)   # exact halves round down (the solver's count)
    elif mode == 'up': n = math.ceil(x - 0.5 + 1e-9)    # exact halves round up
    else: n = math.ceil(x)
    return max(1, n)
span, owners = {}, {}
for pi, p in enumerate(d):
    for c in p['columns']:
        h = [idx(z) for z in c['heights']]
        for k, e in enumerate(c['edges']):
            span[e] = (min(h[k], h[k+1]), max(h[k], h[k+1]))
            o = owners.setdefault(e, [])
            if not o or o[-1] != pi: o.append(pi)
U = [set(idx(z) for c in p['columns'] for z in c['heights']) for p in d]
while True:
    add = set()
    for e, o in owners.items():
        if len(o) < 2: continue
        lo, hi = span[e]
        for p in o:
            for g in U[p]:
                if lo < g < hi:
                    for q in o:
                        if q != p and g not in U[q]: add.add((q, g))
    if not add: break
    for q, g in add: U[q].add(g)
for mode in ('down', 'up'):
    diff = added = tot_new = 0
    for pi, r in enumerate(rows):
        hs = [reps[k] for k in sorted(U[pi])]
        ln = sum(count(b - a, mode) for a, b in zip(hs, hs[1:]))
        today = int(r['layers_today']); cap = int(r['cap_cells'])
        tot_new += ln
        if ln != today: diff += 1
        added += (ln - today) * cap
    print(f"rule exact-halves-{mode}: layers {tot_new}, pieces with more/other layers than the solved today {diff}, cells added {added}")
