#!/usr/bin/env python3
"""W6-16 BOUND: a DIAGNOSIS of the `repeated` reflect lines (section 8.2), not a rule and not a judgement of `bound.py`.
python3 mirrordiag.py --jobs 8 > mirrordiag.md
Every `reflect` line of `bound.py`'s full run that `flight2x` flags `repeated` is walked again with ONE change in the
harness: the mirror is about the fan triangle that is hit, not about the face's mean plane (what today's tracker and the
harness do). It says how many stop repeating, and how many of the repeating legs start on two or more boundary faces
(a hull edge or vertex, where several mirrors of length 0 are correct)."""
import argparse
import multiprocessing as mp
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import WARPS
import bound as BD
import lines as LN

KINDS = [k for k in LN.BOUND_KINDS if k.startswith("reflect/")]


def faces_at(M, p):
    return sum(1 for f in M.faces if f.right == NONE and any(norm3(sub3(p, LN.closest_on_triangle(p, *t.pts))) <= 1e-9 for t in f.tris))


def task(a):
    g, w, o, seed, kind, n = a
    M = BD.get_mesh(g, w, o)
    B = 8 * EPS * max(max(abs(x) for v in M.verts for x in v), 1.0)
    case = f"{g}/{w}/{o}"
    out = []  # (first leg repeated: faces at the point, what the triangle mirror does, line number)
    for i in range(n):
        spec = LN.gen_bound(M, case, seed, kind, i)
        if spec is None:
            continue
        cache = {}
        for c in spec["starts"]:
            x = BD.walk_line(M, spec, "flight2x", c, B, cache)
            if x == "skip" or not x[0]["repeat"]:
                continue
            y = BD.walk_line(M, spec, "flight2x", c, B, cache, tri_mirror=True)
            after = "skip" if y == "skip" else "repeated" if y[0]["repeat"] else "other failure" if BD.failed(y[0]) else "passes"
            out.append((min(faces_at(M, x[0]["o"]), 3), after, i))
            break
    return a, out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--geoms", default="a,b,c,d,e,f")
    ap.add_argument("--n", type=int, default=100)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    a = ap.parse_args()
    tasks = [(g, w, o, s, k, a.n) for g in a.geoms.split(",") for w in WARPS for o in ("origin", "offset")
             for s in (1, 2, 3) for k in KINDS]
    with mp.Pool(a.jobs) as pool:
        res = sorted(pool.imap_unordered(task, tasks, chunksize=1))
    tab, first = {}, {}
    for (g, w, o, s, k, n), out in res:
        for nf, after, i in out:
            tab.setdefault((g, nf), {}).setdefault(after, 0)
            tab[(g, nf)][after] += 1
            first.setdefault((g, nf, after), (f"{g}/{w}/{o}", s, k, i))
    cols = ["passes", "repeated", "other failure", "skip"]
    print("| geometry | boundary faces at the leg's start | `repeated` with the mean-plane mirror | " +
          " | ".join(f"with the triangle mirror: {c}" for c in cols) + " |")
    print("|---|---|---|" + "---|" * len(cols))
    for key in sorted(tab):
        t = tab[key]
        print(f"| {key[0]} | {key[1]}{'+' if key[1] == 3 else ''} | {sum(t.values())} | " + " | ".join(str(t.get(c, 0)) for c in cols) + " |")
    print("\nFirst line of each cell (case, seed, kind, line):")
    for key in sorted(first):
        print(f"- {key}: {first[key]}")


if __name__ == "__main__":
    main()
