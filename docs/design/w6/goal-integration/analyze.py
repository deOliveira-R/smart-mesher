import sys, os, collections
# usage: analyze.py deck  -> table of goals and plan differences
d = sys.argv[1]


def goals(path):
    g = collections.defaultdict(dict)
    q = collections.defaultdict(dict)
    for l in open(path):
        _, e, m, v, n = l.split()
        g[m][e] = float(v)
        q[m][e] = int(n)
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
print(f"{'method':10} {'evals mean':>10} {'max':>7} {'maxerr':>9} {'#err>1e-3':>9} | plan diff vs ref (edges,pairs) | vs old1e-10")
for m in g:
    qs = list(q[m].values())
    err = [abs(g[m][e] - ref[e]) for e in ref]
    sm = solved(m)
    print(f"{m:10} {sum(qs)/len(qs):10.0f} {max(qs):7d} {max(err):9.2e} {sum(1 for x in err if x > 1e-3):9d} | {diff(sm, sref)} | {diff(sm, sold)}")
mn = min(abs((v % 1.0) - 0.5) for v in ref.values())
print("min distance of a reference goal to a half-integer:", mn, " within 1e-3:", sum(1 for v in ref.values() if abs((v % 1.0) - 0.5) < 1e-3), " within 1e-2:", sum(1 for v in ref.values() if abs((v % 1.0) - 0.5) < 1e-2))
print("goal range", min(ref.values()), max(ref.values()))
