#!/usr/bin/env python3
"""W6-16 BOUND: a DIAGNOSIS of the `reflect` lines that `flight2x` flags `repeated` or `noface` (section 8.2), not a rule
and not a judgement of `bound.py`.   python3 mirrordiag.py --jobs 8 > mirrordiag.md
Each such line of `bound.py`'s full run is walked again, from the same start cell, with one or two changes in the harness:
  tri mirror   mirror about the fan triangle that is hit, not about the face's mean plane (today's tracker does the latter);
  tri face     where a ray of length 0 asks which face it leaves through (rule d2), choose by the triangles at the point
               (largest d.n_t > 0) and not by the faces' mean planes.
The judge flags three mirrored legs of length 0 in a row. To tell a corner from a loop, a line flagged so is continued for up
to 60 legs: it either advances after exactly 3 such legs, or after 4 to 19, or makes 20 of them in a row (`stuck`)."""
import argparse
import multiprocessing as mp
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import WARPS
import bound as BD
import flight as FL
import lines as LN

KINDS = [k for k in LN.BOUND_KINDS if k.startswith("reflect/")]
RULE_FACE = FL.leaving_face
VARIANTS = [("as the harness", False, False), ("tri mirror", False, True), ("tri face", True, False), ("tri face + tri mirror", True, True)]


def faces_at(M, p):
    return sum(1 for f in M.faces if f.right == NONE and any(norm3(sub3(p, LN.closest_on_triangle(p, *t.pts))) <= 1e-9 for t in f.tris))


def tri_face(M, line, last):
    """The diagnosis' face choice: `flight.leaving_face` with the triangles within `tol` in place of the mean planes."""
    best = {}
    for fa in M.faces:
        if fa.right != NONE:
            continue
        for t in fa.tris:
            if norm3(sub3(line.o, LN.closest_on_triangle(line.o, *t.pts))) <= TOL:
                n = unit3(cross3(sub3(t.pts[1], t.pts[0]), sub3(t.pts[2], t.pts[0])))
                if dot3(n, fa.nrm) < 0:
                    n = mul3(n, -1.0)
                best[fa.ix] = max(best.get(fa.ix, -math.inf), dot3(n, line.d))
    if best.get(last, 0.0) > 0:
        return last
    out = [(-v, f) for f, v in best.items() if v > 0]
    return min(out)[1] if out else NONE


def outcome(M, spec, c, B, cache, face, mirror):
    """What one variant does with the line from start cell c."""
    FL.leaving_face = tri_face if face else RULE_FACE
    try:
        walk = lambda **k: BD.walk_line(M, spec, "flight2x", c, B, cache, tri_mirror=mirror, **k)
        y = walk()
        if y == "skip":
            return "skip"
        j = y[0]
        if j.get("noface"):
            return "noface"
        if not j["repeat"]:
            return "other failure" if BD.failed(j) else "passes"
        for limit, name in ((4, "corner: 3 zero legs, then "), (20, "4 to 19 zero legs, then ")):
            z = walk(max_legs=60, zero_limit=limit)
            if z != "skip" and not z[0]["repeat"]:
                return name + ("noface" if z[0].get("noface") else "another failure" if BD.failed(z[0]) else "advances, no failure")
        return "stuck (20 zero legs in a row)"
    finally:
        FL.leaving_face = RULE_FACE


def task(a):
    g, w, o, seed, kind, n = a
    M = BD.get_mesh(g, w, o)
    B = 8 * EPS * max(max(abs(x) for v in M.verts for x in v), 1.0)
    case = f"{g}/{w}/{o}"
    out = []  # (flag under the harness, faces at the leg's start, outcome per variant, line number)
    for i in range(n):
        spec = LN.gen_bound(M, case, seed, kind, i)
        if spec is None:
            continue
        cache = {}
        for c in spec["starts"]:
            x = BD.walk_line(M, spec, "flight2x", c, B, cache)
            if x == "skip" or not (x[0]["repeat"] or x[0].get("noface")):
                continue
            flag = "noface" if x[0].get("noface") else "repeated"
            res = tuple(outcome(M, spec, c, B, cache, face, mirror) for _, face, mirror in VARIANTS)
            out.append((flag, min(faces_at(M, x[0]["o"]), 3), res, i))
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
    counts, faces, lines = {}, {}, []
    for (g, w, o, s, k, n), out in res:
        for flag, nf, outs, i in out:
            faces[(g, flag, nf)] = faces.get((g, flag, nf), 0) + 1
            for (name, _, _), r in zip(VARIANTS, outs):
                counts.setdefault((g, flag, r), {}).setdefault(name, 0)
                counts[(g, flag, r)][name] += 1
            if any(r not in ("passes", "noface") for r in outs[1:]) or outs[0].startswith("stuck"):
                lines.append(f"- {g}/{w}/{o}, seed {s}, {k}, line {i} ({flag}): " + "; ".join(f"{v[0]}: {r}" for v, r in zip(VARIANTS, outs)))
    print("# W6-16 mirrordiag: the `reflect` lines `flight2x` flags `repeated` or `noface`\n")
    print("Flagged lines by boundary faces at the leg's start (3+ = three or more)\n")
    print("| geometry | flag | faces | lines |\n|---|---|---|---|")
    for (g, flag, nf), v in sorted(faces.items()):
        print(f"| {g} | {flag} | {nf}{'+' if nf == 3 else ''} | {v} |")
    print("\n| geometry | flag (harness) | outcome | " + " | ".join(v[0] for v in VARIANTS) + " |")
    print("|---|---|---|" + "---|" * len(VARIANTS))
    for key in sorted(counts):
        print(f"| {key[0]} | {key[1]} | {key[2]} | " + " | ".join(str(counts[key].get(v[0], 0)) for v in VARIANTS) + " |")
    print("\nLines that some variant neither passes nor ends with `noface`, or that the harness' own mirror leaves stuck:")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
