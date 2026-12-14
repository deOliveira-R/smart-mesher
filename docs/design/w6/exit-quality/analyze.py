import sys, re, math, collections
# usage: analyze.py <prints.txt>  -- localises the worst quality entries (mini 3x3, pitch 1.26, centre cell = guide tube)
# Prints, per metric, the worst entries grouped by region, pin cell, and polar position in the pin cell
# (r from the cell centre, angle), collapsing the axial layers (same x,y).
L = open(sys.argv[1]).read().split("\n")
vols = {}
for l in L:
    p = l.split()
    if p and p[0] == "vol":
        vols[p[1]] = float(p[2])
def region(v):
    a = vols.get(v, 0) / 20.0   # area per unit height (z = +-10)
    for name, ar in [("fuel", 0.52707), ("gap", 0.02184), ("clad", 0.15991), ("water", 0.87878), ("gt-inner", 0.98520), ("gt-ring", 0.14577), ("gt-water", 0.45663)]:
        if abs(a - ar) < 2e-3: return name
    return "?"
rows = collections.defaultdict(list)
for l in L:
    m = re.match(r"worst (\w+) (\S+) (\w+) \[([^\]]+)\] (Volume#\d+) (.*)", l)
    if not m: continue
    met, val, gr, loc, v, near = m.groups()
    x, y, z = [float(s) for s in loc.split(",")]
    rows[met].append((float(val), gr, x, y, z, v, near))
for met, rs in rows.items():
    print("==", met, "worst", len(rs), "entries; value range", rs[0][0], rs[-1][0])
    g = collections.OrderedDict()
    for val, gr, x, y, z, v, near in rs:
        i, j = round(x / 1.26), round(y / 1.26)
        cx, cy = 1.26 * i, 1.26 * j
        r = math.hypot(x - cx, y - cy)
        ang = math.degrees(math.atan2(y - cy, x - cx))
        key = (region(v), v, (i, j), round(r, 3), round(ang, 1))
        g.setdefault(key, []).append((val, z))
    for k, v in g.items():
        zs = sorted(z for _, z in v)
        print(f"  {k[0]:9s} {k[1]:10s} cell{k[2]} r={k[3]:.3f} ang={k[4]:7.1f}  n_layers={len(v)} max={max(a for a,_ in v):.4g} min={min(a for a,_ in v):.4g}")
