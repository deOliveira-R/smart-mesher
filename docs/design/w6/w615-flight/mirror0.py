#!/usr/bin/env python3
"""W6-16 BOUND: what a ray that ENDS in the middle of a face it runs in does at a MIRROR.   python3 mirror0.py [--jobs 8] [--n 10]
Every line of the in-surface kinds that flight2x ends away from a critical point is mirrored as `bound.walk_line` mirrors it
(d - 2 (d.n) n, n the mean-plane normal of the face; a fresh line from `pos` in the face's cell) for up to five more legs.
The output holds no time and no job count."""
import argparse
import collections
import math
import multiprocessing as mp
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import WARPS
import lines as LN
import today
import run
import bound as BD

KINDS = [f"start_boundary/{w}/tan" for w in LN.WHERE] + ["in_face/start", "in_face/through"] + [f"enter_outside/{w}/graze" for w in LN.WHERE]


def task(a):
    g, w, o, seed, kind, n = a
    M = BD.get_mesh(g, w, o)
    step = run.RULES["flight2x"]
    c = collections.Counter()
    most = 0.0
    for i in range(n):
        sp = LN.gen_bound(M, f"{g}/{w}/{o}", seed, kind, i)
        if sp is None:
            continue
        ref = BD.get_ref(M, {}, sp["P0"], sp["d"])
        if not isinstance(ref, tuple) or ref[1] is None:
            continue
        crit = ref[1][1]
        R = max(abs(x) for v in M.verts for x in v)
        B = 8 * EPS * max(R, 1.0)
        c["lines that run in a surface"] += 1
        for c0 in sp["starts"]:
            st = today.St(c0, sp["P0"], sp["d"])
            steps, status, _, _ = run.run_ray(M, step, st)
            T = math.fsum(l for _, l in steps)
            if status != "end" or min(abs(T - y) for y in crit) <= B + 1e-9:
                continue
            c["ends mid-face (first start cell that does)"] += 1
            ahead = [y for y in crit if y > T]
            if ahead:
                most = max(most, min(ahead) - T)
            f = st.entry
            if f == NONE or M.faces[f].right != NONE:
                c["no boundary face reported"] += 1
                break
            nrm = M.faces[f].nrm
            dn = dot3(st.dir, nrm)
            c["d.n == 0 (the mirror leaves d as it is)" if dn == 0.0 else
              "0 < |d.n| <= 1e-15" if abs(dn) <= 1e-15 else "|d.n| > 1e-15"] += 1
            lengths = []
            out = None
            for _leg in range(5):
                nrm = M.faces[f].nrm
                st.dir = sub3(st.dir, mul3(nrm, 2.0 * dot3(st.dir, nrm)))
                st.cell, st.entry = M.faces[f].left, f
                steps, status, _, _ = run.run_ray(M, step, st)
                if status != "end":
                    out = "a later leg is " + status
                    break
                lengths.append(math.fsum(l for _, l in steps))
                f = st.entry
                if f == NONE or M.faces[f].right != NONE:
                    out = "no boundary face reported after a mirror"
                    break
            if out is None:
                zero = sum(l <= 1e-9 for l in lengths)
                out = ("STUCK: five mirrored legs of length 0" if zero == 5 else
                       "the next leg has length 0, a later one advances" if lengths[0] <= 1e-9 else
                       "the next leg advances")
            c[out] += 1
            break
    return kind, c, most


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--n", type=int, default=10)
    a = ap.parse_args()
    tasks = [(g, w, o, s, k, a.n) for g in "abcde" for w in WARPS for o in ("origin", "offset") for s in (1, 2, 3) for k in KINDS]
    with mp.Pool(a.jobs) as pool:
        res = pool.map(task, tasks, chunksize=1)
    total = collections.Counter()
    most = 0.0
    for _, c, m in res:
        total.update(c)
        most = max(most, m)
    print(f"# W6-16 mirror0: flight2x, lines that end mid-face, mirrored (n {a.n} per case, seed and kind)")
    for k in sorted(total):
        print(f"- {k}: {total[k]}")
    print(f"- longest stretch from such an end to the next critical point of the line: {most:.6g}")


if __name__ == "__main__":
    main()
