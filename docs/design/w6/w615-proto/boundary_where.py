"""Audit1728 starts under flight2x, split by where the float start is (on a box plane, outside, inside). usage: python3 boundary_where.py <delta>"""
import sys, os, collections, math
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'w615-flight'))
from core import *
from geoms import build
import today, run
from reference import locate_exact
import audit1728 as A
delta = float(sys.argv[1]); step = run.RULES["flight2x"]
M = build("b", delta, "origin")
cnt = collections.Counter()
for f in M.faces:
    if f.right == NONE: continue
    ap, nrm = f.apex, f.nrm
    u = unit3(cross3(nrm, (0.0, 0.0, 1.0))); v = cross3(nrm, u)
    for k in range(24):
        th = math.pi * k / 24
        for eps in (0.0, 1e-9, 1e-3):
            for off in (0.0, 1e-13, 1e-9, 1e-7, 1e-5, 1e-3):
                d = unit3(add3(add3(mul3(u, math.cos(th)), mul3(v, math.sin(th))), mul3(nrm, eps)))
                side = unit3(cross3(d, nrm))
                base = add3(add3(ap, mul3(side, off * 0.6)), mul3(nrm, off * 0.8))
                cl = A.clip_box(base, d, (-1, -1, 0), (1, 1, 1))
                if cl is None: continue
                p0 = madd3(base, d, cl[0])
                c0 = NONE
                for e in (1e-9, 3.1e-9, 1e-8, 3.7e-8):
                    try: c0 = locate_exact(M, frs(madd3(base, d, cl[0] + e))); break
                    except ArithmeticError: pass
                if c0 == NONE: continue
                lo, hi = (-1, -1, 0), (1, 1, 1)
                out = any(p0[i] < lo[i] or p0[i] > hi[i] for i in range(3))
                on = (not out) and any(p0[i] == lo[i] or p0[i] == hi[i] for i in range(3))
                where = "outside" if out else ("on" if on else "inside")
                st = today.St(c0, p0, d)
                steps, status, nc, runs = run.run_ray(M, step, st)
                cnt[(where, status)] += 1
for k in sorted(cnt): print(k, cnt[k])
