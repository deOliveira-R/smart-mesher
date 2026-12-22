#!/usr/bin/env python3
"""W6-16 BOUND, stage "extra": what the reviews list as not covered, as far as this model can.  python3 extra.py [--quick]

locate: `locate_mesh` of crates/sm-rt/src/tracker.rs, as read (no hint). Candidates = the cells whose box padded by `tol`
  holds p, ascending id. An all-planar convex cell: `convex_probe` (plane slacks against tol; on a face with slack <= 0 the
  direction must not have md >= 0). Another cell: `generic_probe`: a face within tol of p -> ON, and the direction "enters"
  if p + e d is inside for e in (1e-3 tol, 2 tol); else inside or not. The first IN cell wins; else the lowest ON cell
  that the direction enters, else the lowest tangent one, else outside. NOT modelled: the float ray cast of
  `raycast_inside` (the exact containment of reference.py stands for it), the hint walk, facet trackers, the kd leaf path.
jump:   a delta-tracking jump inside the mesh after k steps of flight2x: pos = fl(pos + s d), cell = locate's choice (and
  every cell near the point), the flight fields of the state LEFT AS THEY WERE (the validity equality must drop the line).
  s = 0 (the line must stay), s random, s = the exact distance to the next surface (the point lands on it).
resume: a region boundary or a Limit hands the state back to the caller: after every step the state is rebuilt from its
  fields alone (no cached line) and random Limits are asked. The walk must be that of the uninterrupted run: same cells
  and, merged, the same chords to the bound B."""
import argparse
import collections
import hashlib
import math
import multiprocessing as mp
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import WARPS
from reference import locate_exact, merge_thresh
import lines as LN
import today
import run
import bound as BD


def convex_probe(M, c, p, d, tol):
    worst, on, into, leaving = 0.0, False, True, False
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        slack = s * (fa.d - dot3(fa.nrm, p))
        if slack < -tol:
            worst = min(worst, slack)
        elif slack <= tol:
            on = True
            if slack <= 0.0:
                md = s * dot3(fa.nrm, d)
                if md >= 0.0:
                    into = False
                if md > GRAZE_COS:
                    leaving = True
    if worst < 0.0:
        return "out", 0
    if not on:
        return "in", 0
    return "on", 0 if into else 2 if leaving else 1


def inside(M, c, p):
    try:
        return locate_exact(M, frs(p)) == c
    except ArithmeticError:
        return False


def generic_probe(M, c, p, d, tol):
    on = any(norm3(sub3(p, LN.closest_on_triangle(p, *t.pts))) <= tol for f in M.cell_faces[c] for t in M.faces[f].tris)
    if not on:
        return ("in" if inside(M, c, p) else "out"), 0
    enters = any(inside(M, c, madd3(p, d, e)) for e in (1e-3 * tol, 2.0 * tol))
    return "on", 0 if enters else 2


def locate(M, p, d, tol=TOL):
    """The cell `locate` returns for (p, d), or NONE (outside)."""
    best = [None, None, None]
    for c in range(M.nc):
        pts = [M.verts[v] for f in M.cell_faces[c] for v in M.faces[f].ring]
        if any(p[k] < min(q[k] for q in pts) - tol or p[k] > max(q[k] for q in pts) + tol for k in range(3)):
            continue
        kind, rank = (convex_probe if M.convex[c] else generic_probe)(M, c, p, d, tol)
        if kind == "in":
            return c
        if kind == "on" and best[rank] is None:
            best[rank] = c
    for b in best[:2]:
        if b is not None:
            return b
    return NONE


def judged(M, ref, steps, status, nc, runs, B):
    if isinstance(ref, tuple):
        if ref[1] is None:
            return None
        return BD.judge_adm(ref[1][0], ref[1][1], steps, status, B)
    if ref.ambig:
        return None
    return BD.judge_leg(ref, steps, status, nc, runs, B)


def task(a):
    g, w, o, seed, what, n = a
    M = BD.get_mesh(g, w, o)
    R = max(abs(x) for v in M.verts for x in v)
    B = 8 * EPS * max(R, 1.0)
    case = f"{g}/{w}/{o}"
    cnt = collections.Counter()
    first = None
    h = hashlib.sha256()
    step = run.RULES["flight2x"]
    if what == "locate":
        for kind in LN.BOUND_KINDS:
            if kind in ("audit", "gate"):
                continue
            for i in range(n):
                spec = LN.gen_bound(M, case, seed, kind, i)
                if spec is None:
                    continue
                c = locate(M, spec["P0"], spec["d"])
                one = dict(spec, starts=[c])
                res = BD.walk_line(M, one, "flight2x", c, B, {})
                if res == "skip":
                    cnt["skipped"] += 1
                    continue
                cnt["lines"] += 1
                cnt["locate says outside"] += c == NONE
                cnt["choice not among the cells the full run started"] += c not in spec["starts"]
                if BD.failed(res[0]):
                    j = res[0]
                    k = "midface" if j.get("midface") and not j["lost"] and not j.get("midend") else "failed"
                    cnt[k] += 1
                    cnt["of the failed, end or enter mid-face"] += bool(j.get("midend"))
                    if k == "failed" and not j.get("midend"):
                        what = "touch_hull" if kind.startswith("touch_hull") else kind.split("/")[0]
                        cnt[f"of the failed, not mid-face: {what} on {g}"] += 1
                    if k == "failed" and first is None:
                        first = (case, seed, kind, i, c, res[0]["info"], res[0]["trk"], res[0]["ref"])
    else:
        for i in range(n):
            r = LN.rng_for(seed, case, what, i)
            spec = LN.gen_bound(M, case, seed, f"reflect/{LN.WHERE[i % 4]}", i)
            if spec is None:
                continue
            P0, d = spec["P0"], spec["d"]
            h.update(repr(([x.hex() for x in P0], [x.hex() for x in d])).encode())
            c0 = spec["starts"][0]
            if what == "resume":
                st = today.St(c0, P0, d)
                whole, status, _, _ = run.run_ray(M, step, st)
                st = today.St(c0, P0, d)
                steps, status2 = [], "cap"
                for _ in range(300):
                    md = math.inf if r.random() < 0.5 else r.uniform(0.0, 1.0)
                    cell = st.cell
                    try:
                        L, end = step(M, st, md)
                    except today.Lost as e:
                        status2 = "lost:" + e.why
                        break
                    steps.append((NONE if end in ("enter", "limit_out") else cell, L))
                    if end == "boundary":
                        status2 = "end"
                        break
                    st = st.copy()  # the fields only: the cached line of the old object is gone
                a_, b_ = merge_thresh(whole, 1e-9), merge_thresh(steps, 1e-9)
                cnt["lines"] += 1
                if status != "end" or status2 != "end" or [c for c, _ in a_] != [c for c, _ in b_] or any(abs(x[1] - y[1]) > B for x, y in zip(a_, b_)):
                    cnt["failed"] += 1
                    first = first or (case, seed, i, status, status2, run.fmt_seq(a_), run.fmt_seq(b_))
                continue
            st = today.St(c0, P0, d)
            k = r.randrange(0, 3)
            done = False
            before = []
            for _ in range(k):
                try:
                    cell0 = st.cell
                    L, end = step(M, st, math.inf)
                    before.append((NONE if end == "enter" else cell0, L))
                except today.Lost:
                    done = True
                    cnt["failed"] += 1
                    break
                if end == "boundary":
                    done = True
                    break
            if done:
                continue
            how = ("zero", "random", "onto")[i % 3]
            ref0 = BD.get_ref(M, {}, st.pos, d)
            if isinstance(ref0, tuple) or not ref0.crit:
                continue
            dist = [float(s) * ref0.dn for s in ref0.crit]
            if how == "zero":
                s = 0.0
            elif how == "random":
                s = r.uniform(0.0, dist[-1])
            else:
                s = dist[r.randrange(len(dist))]
            pos = madd3(st.pos, d, s)
            c = locate(M, pos, d)
            # a jump of length 0 is no jump: the line stays, so the reference is that of the ORIGINAL line (steps before
            # the jump + steps after it), not of a line rebuilt from the rounded position
            ref = BD.get_ref(M, {}, P0, d) if s == 0.0 else BD.get_ref(M, {}, pos, d)
            for cell in sorted(set(LN.near_cells(M, pos, TOL)) | {c}):
                jst = st.copy()  # the old flight fields stay
                jst.pos = pos
                jst.cell = c if how == "zero" and s == 0.0 and cell == c else cell
                if s == 0.0:
                    jst.cell = st.cell  # not a jump: the particle has not moved
                steps, status, nc, runs = run.run_ray(M, step, jst)
                if s == 0.0:
                    steps, runs = before + steps, []
                j = judged(M, ref, steps, status, nc, runs, B)
                if j is None:
                    cnt["skipped"] += 1
                    continue
                cnt["lines " + how] += 1
                cnt["lines"] += 1
                if BD.failed(j):
                    k_ = "midface" if j.get("midface") and not j["lost"] and not j.get("midend") else "failed"
                    cnt[k_] += 1
                    cnt["of the failed, end or enter mid-face"] += bool(j.get("midend"))
                    cnt[k_ + " " + how] += 1
                    if k_ == "failed" and first is None:
                        first = (case, seed, i, how, cell, s, j.get("info"), run.fmt_seq(merge_thresh(steps, 1e-9)))
                if s == 0.0:
                    break
    return a, cnt, first, h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--n", type=int, default=0)
    a = ap.parse_args()
    warps, seeds = ([0.02], [1]) if a.quick else (WARPS, [1, 2, 3])
    n = {"locate": a.n or (2 if a.quick else 25), "jump": a.n or (12 if a.quick else 150), "resume": a.n or (12 if a.quick else 150)}
    tasks = [(g, w, o, s, what, n[what]) for what in n for g in "abcde" for w in warps for o in ("origin", "offset") for s in seeds]
    with mp.Pool(a.jobs) as pool:
        res = pool.map(task, tasks, chunksize=1)
    total = collections.defaultdict(collections.Counter)
    first = {}
    hl = hashlib.sha256()
    for t, cnt, f, h in res:  # pool.map keeps the order of the tasks
        total[t[4]].update(cnt)
        hl.update(h.encode())
        if f and t[4] not in first:
            first[t[4]] = f
    print(f"# W6-16 extra: flight2x under locate's choice, delta jumps, resumed states (warps {warps}, seeds {seeds}, n {n})")
    for what in n:
        print(f"- {what}: " + ", ".join(f"{k} {v}" for k, v in sorted(total[what].items())) + f"; failed {total[what]['failed']}")
        if what in first:
            print(f"  first failure: {first[what]}")
    print(f"lines sha256 {hl.hexdigest()}")


if __name__ == "__main__":
    main()
