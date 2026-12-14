"""Mesh effect of the S1 candidates, from the print files the job wrote (prints-<deck>-<name>.txt).
usage: python3 mesh_stats.py <dir with base/ a/ b/>"""
import os
import re
import sys

root = sys.argv[1]
variants = ["base", "a", "b"]
cases = [("mini", "hex"), ("mini", "wedge"), ("n5", "hex"), ("n5", "wedge"), ("n9", "hexspeed1")]


def load(v, deck, name):
    p = os.path.join(root, v, f"prints-{deck}-{name}.txt")
    return open(p).read() if os.path.exists(p) else None


def field(t, key):
    m = re.search(rf"^{key} (.*)$", t, re.M)
    return m.group(1) if m else "?"


def metrics(t):
    out = {}
    for m in re.finditer(r"^metric (\S+) count (\d+) mean (\S+) min (\S+) max (\S+) warn (\d+) fail (\d+)", t, re.M):
        out[m.group(1)] = (m.group(4), m.group(5), m.group(6), m.group(7))
    return out


def volumes(t):
    by = re.search(r"^by_owner (.*)$", t, re.M)
    mesh = [float(x) for x in re.findall(r"TopoVolume#\d+: ([0-9.e+-]+)", by.group(1))] if by else []
    cad = [float(x) for x in re.findall(r"^cad Volume#\d+ ([0-9.e+-]+)", t, re.M)]
    ms, cs = sorted(mesh), sorted(cad)
    worst = max((abs(a - b) / b for a, b in zip(ms, cs)), default=float("nan"))
    return len(mesh), len(cad), sum(mesh), sum(cad), worst


def ivs(t):
    d = {}
    for l in t.splitlines():
        if l.startswith("iv "):
            f = l.split()
            e, n, g = f[1], int(f[2]), float(f[3])
            x0, x1, y0, y1, z0, z1 = map(float, f[4:10])
            circle = abs((x1 - x0) - 0.836) < 1e-6 and abs((y1 - y0) - 0.836) < 1e-6 and abs(z1 - z0) < 1e-9
            d[e] = (n, g, circle, round(z0))
    return d


for deck, name in cases:
    ts = {v: load(v, deck, name) for v in variants}
    if any(t is None for t in ts.values()):
        print(f"\n### {deck} {name}: missing", [v for v, t in ts.items() if t is None])
        continue
    print(f"\n### {deck} {name}")
    print(f"{'':10}" + "".join(f"{v:>26}" for v in variants))
    for key in ["cells", "hashes", "mesh_volume", "valid"]:
        print(f"{key:10}" + "".join(f"{field(ts[v], key)[:25]:>26}" for v in variants))
    vs = {v: volumes(ts[v]) for v in variants}
    print(f"{'vol worst':10}" + "".join(f"{vs[v][4]:>26.3e}" for v in variants) + "   (max |mesh-CAD|/CAD over volumes)")
    print(f"{'vol sum':10}" + "".join(f"{vs[v][2]:>26.10f}" for v in variants) + f"   CAD {vs['base'][3]:.10f}")
    ms = {v: metrics(ts[v]) for v in variants}
    for mt in ms["base"]:
        row = f"{mt:10}"
        for v in variants:
            mn, mx, w, f = ms[v].get(mt, ("?",) * 4)
            row += f"{'min ' + mn[:9] + ' max ' + mx[:9] + ' f' + f:>26}"
        print(row)
    iv = {v: ivs(ts[v]) for v in variants}
    base = iv["base"]
    circ = [e for e, x in base.items() if x[2]]
    print(f"goal edges {len(base)}, rim circles r=0.418: {len(circ)}")
    for v in variants:
        d = iv[v]
        tot = sum(x[0] for x in d.values())
        ctot = sum(d[e][0] for e in circ if e in d)
        chg_n = [e for e in base if e in d and d[e][0] != base[e][0]]
        rel = [abs(d[e][1] - base[e][1]) / base[e][1] for e in base if e in d]
        mv = [r for r in rel if r > 0]
        cg = [abs(d[e][1] - base[e][1]) / base[e][1] for e in circ if e in d]
        print(f"  {v:5} goal-edge intervals {tot}, on rim circles {ctot} (counts {sorted(set(d[e][0] for e in circ))}), edges with a changed count vs base {len(chg_n)},"
              f" goals moved {len(mv)}, max rel goal change {max(rel) if rel else 0:.2e}, mean over moved {(sum(mv) / len(mv)) if mv else 0:.2e},"
              f" on rims max {max(cg) if cg else 0:.2e}")
        if v != "base":
            absd = [(abs(d[e][1] - base[e][1]), e) for e in base if e in d]
            absd.sort(reverse=True)
            print(f"        largest absolute goal changes (intervals): " + ", ".join(f"{e}:{a:.2e}" for a, e in absd[:3]))
