import sys, os, collections
# usage: analyze.py deck  -> table of goals and plan differences (see docs/design/w6/goal-integration.md)
d = sys.argv[1]
FL = collections.defaultdict(dict)


def goals(path):
    g = collections.defaultdict(dict)
    q = collections.defaultdict(dict)
    for l in open(path):
        f = l.split()
        e, m, v, n = f[1], f[2], f[3], f[4]
        g[m][e] = float(v)
        q[m][e] = int(n)
        if len(f) > 5:
            FL[m][e] = int(f[5])
    return g, q


g, q = goals(os.path.join(d, "d.txt.ref"))
ref = g["ref"]


def solved(sel):
    p = os.path.join(d, "s.txt." + sel.replace(":", "_"))
    if not os.path.exists(p):
        return None
    blocks = []
    for l in open(p):
        if l.startswith("SOLVE"):
            blocks.append({})
        else:
            _, e, n = l.split()
            blocks[-1][e] = int(n)
    return blocks


def diff(a, b):
    if a is None or b is None or len(a) != len(b):
        return None
    edges = set()
    pairs = 0
    for x, y in zip(a, b):
        for e in x:
            if x[e] != y.get(e):
                pairs += 1
                edges.add(e)
    return len(edges), pairs


sref = solved("ref")
sold = solved("old:1e-10")
print(f"{d}: edges {len(ref)} solve-blocks {None if sref is None else len(sref)}")
print(f"{'method':10} {'capped':>6} {'unconv':>6} {'evals mean':>10} {'max':>7} {'maxerr':>9} {'#err>1e-3':>9} | plan diff vs ref (edges,pairs) | vs old1e-10")
for m in g:
    if m.startswith("dense:"):
        continue
    qs = list(q[m].values())
    err = [abs(g[m][e] - ref[e]) for e in ref]
    sm = solved(m)
    capped = sum(1 for x in FL[m].values() if x == 1)
    unconv = sum(1 for x in FL[m].values() if x == 2)
    print(f"{m:10} {capped:6d} {unconv:6d} {sum(qs)/len(qs):10.0f} {max(qs):7d} {max(err):9.2e} {sum(1 for x in err if x > 1e-3):9d} | {diff(sm, sref)} | {diff(sm, sold)}")
dist = {e: abs((v % 1.0) - 0.5) for e, v in ref.items()}
distinct = len({round(v, 8) for v in ref.values()})
print("min distance of a reference goal to a half-integer:", min(dist.values()), "; distinct goals (1e-8):", distinct)
print("edges within 1e-4 of a half-integer:", sum(1 for x in dist.values() if x < 1e-4), " within 1e-3:", sum(1 for x in dist.values() if x < 1e-3), " within 1e-2:", sum(1 for x in dist.values() if x < 1e-2))
for m in g:
    if m.startswith("new:"):
        r = min(dist[e] / max(abs(g[m][e] - ref[e]), 1e-300) for e in ref)
        print(f"  {m}: min over edges of (distance to half-integer / actual error) = {r:.3g}")
print("goal range", min(ref.values()), max(ref.values()))
nearest = sorted(dist, key=dist.get)[:12]
top = sorted(q["ref"], key=q["ref"].get, reverse=True)[:12]
print("DENSE_EDGES", ",".join(dict.fromkeys(nearest + top)))
for m in g:
    if m.startswith("dense:"):
        ok = [e for e in g[m] if g[m][e] == g[m][e]]
        a = max(abs(g[m][e] - ref[e]) for e in ok)
        print(m, "edges", len(ok), "max |dense - ref| %.2e" % a)
