#!/usr/bin/env python3
"""Check of the harness against the W6-13 audit (w613-audit/graze.rs, graze-summary.log): the same 1,728 lines per delta
(4 interior faces x 24 angles x 3 tilts x 6 offsets) on the slanted block, run through today's rule. The audit found
598 lost at delta 0.02, 655 at 0.2, 0 on the planar control (tracker in Rust). Usage: python3 audit1728.py [rule ...]"""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import build
import today, run
from reference import locate_exact
import multiprocessing as mp
from angles import AUDIT

def clip_box(o, d, lo, hi):
    t0, t1 = -math.inf, math.inf
    for k in range(3):
        if d[k] == 0:
            if o[k] < lo[k] or o[k] > hi[k]: return None
        else:
            a, b = (lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]
            if a > b: a, b = b, a
            t0, t1 = max(t0, a), min(t1, b)
    return (t0, t1) if t0 < t1 else None

def one(args):
    delta, rule = args
    M = build("b", delta, "origin")
    step = run.RULES[rule]
    lost = n = 0
    for f in M.faces:
        if f.right == NONE:
            continue
        ap, nrm = f.apex, f.nrm
        u = unit3(cross3(nrm, (0.0, 0.0, 1.0)))
        v = cross3(nrm, u)
        for ct, st_ in AUDIT:  # cos and sin of pi k / 24, as bits (angles.py): no libm
            for eps in (0.0, 1e-9, 1e-3):
                for off in (0.0, 1e-13, 1e-9, 1e-7, 1e-5, 1e-3):
                    d = unit3(add3(add3(mul3(u, ct), mul3(v, st_)), mul3(nrm, eps)))
                    side = unit3(cross3(d, nrm))
                    base = add3(add3(ap, mul3(side, off * 0.6)), mul3(nrm, off * 0.8))
                    cl = clip_box(base, d, (-1, -1, 0), (1, 1, 1))
                    if cl is None:
                        continue
                    p0 = madd3(base, d, cl[0])
                    c0 = NONE
                    for e in (1e-9, 3.1e-9, 1e-8, 3.7e-8):
                        try:
                            c0 = locate_exact(M, frs(madd3(base, d, cl[0] + e)))
                            break
                        except ArithmeticError:
                            pass
                    if c0 == NONE:
                        continue
                    st = today.St(c0, p0, d)
                    steps, status, nc, runs = run.run_ray(M, step, st)
                    n += 1
                    lost += status != "end"
    return delta, rule, n, lost

if __name__ == "__main__":
    rules = sys.argv[1:] or ["today"]
    jobs = [(dl, r) for dl in (0.0, 0.02, 0.2) for r in rules]
    with mp.Pool(min(len(jobs), 8)) as p:
        for delta, rule, n, lost in p.map(one, jobs):
            print(f"delta {delta} rule {rule}: {lost} lost of {n} lines (audit, Rust tracker: delta 0 -> 0 of 1728, 0.02 -> 598 of 1728, 0.2 -> 655 of 1728)")
