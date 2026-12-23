"""usage: python3 gate_model.py <rule> [inset]. graze_accept.rs cases on geometry (b) under a harness rule. Start cell: for boundary starts, every candidate of
near_cells (as the harness does for start_*) and also locate_exact just inside; for (C), every near cell of the apex."""
import sys, math
import os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'w615-flight'))
from core import *
from geoms import build
import today, run
from reference import locate_exact
from lines import near_cells
import audit1728 as A
from angles import GATE
rule = sys.argv[1]
inset = float(sys.argv[2]) if len(sys.argv) > 2 else 0.0  # start this far inside the hull (0: on the boundary, as the gate does)
step = run.RULES[rule]
for delta in (0.02, 0.2):
    M = build("b", delta, "origin")
    fails = []; n = 0
    for f in M.faces:
        if f.right == NONE: continue
        ap, nrm = f.apex, f.nrm
        u = unit3(cross3(nrm, (0.0, 0.0, 1.0))); v = cross3(nrm, u)
        tang = unit3(add3(mul3(u, GATE[0]), mul3(v, GATE[1])))  # 0.3 rad, as bits (angles.py)
        off = lambda p, k: add3(p, mul3(nrm, k))
        cases = [("A", ap, unit3(off(tang, 1e-3))), ("B", off(ap, 1e-3), tang), ("B'", off(ap, -1e-3), tang), ("inplane", ap, tang)]
        for name, o, d in cases:
            cl = A.clip_box(o, d, (-1, -1, 0), (1, 1, 1))
            p0 = madd3(o, d, cl[0] + inset); want = cl[1] - cl[0] - inset
            cands = set(near_cells(M, frs(p0), 1e-9))
            try: cands.add(locate_exact(M, frs(madd3(o, d, cl[0] + 1e-8))))
            except ArithmeticError: pass
            for c0 in sorted(cands):
                if c0 == NONE: continue
                st = today.St(c0, p0, d)
                steps, status, nc, runs = run.run_ray(M, step, st)
                tot = sum(L for c, L in steps); n += 1
                if status != "end" or abs(tot - want) > 1e-9:
                    fails.append((f.id if hasattr(f,'id') else None, name, c0, status, tot, want))
        for dd in (tang, mul3(tang, -1.0)):
            cl = A.clip_box(ap, dd, (-1, -1, 0), (1, 1, 1)); want = cl[1]
            for c0 in near_cells(M, frs(ap), 1e-9):
                st = today.St(c0, ap, dd)
                steps, status, nc, runs = run.run_ray(M, step, st)
                tot = sum(L for c, L in steps); n += 1
                if status != "end" or abs(tot - want) > 1e-9:
                    fails.append((None, "C", c0, status, tot, want))
    print(f"rule {rule} inset {inset} delta {delta}: {len(fails)} failing of {n} (case, start cell) runs; by case:",
          {k: sum(1 for x in fails if x[1] == k) for k in ("A", "B", "B'", "inplane", "C")})
    for x in fails[:3]: print("  ", x)
