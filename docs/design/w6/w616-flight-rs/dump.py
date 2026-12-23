#!/usr/bin/env python3
"""W6-16 RUST stage 1: what the Python `flight2x` does, step by step, on the harness's own lines.
    python3 dump.py <outfile> [--n-run 20] [--n-bound 3] [--jobs 8] [--geoms a,b,c,d,e,f] [--warps 0,0.00775,...]
The rule is `flight2x_forced` (the same as `flight2x` wherever a mesh has a warped face; at warp 0 it runs the rule too).
Nothing of the Python harness is changed: it is imported from ../w615-flight."""
import argparse
import multiprocessing as mp
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.environ.get("W616_HARNESS", os.path.join(HERE, "..", "w615-flight")))
from core import *
from geoms import build, WARPS
from reference import merge_thresh
import lines as LN
import today
import run
import flight as FL

RULE = "flight2x_forced"


def h(x):
    return struct.pack(">d", float(x)).hex()


def h3(p):
    return " ".join(h(x) for x in p)


def mesh_text(M):
    nv = len(M.verts)
    out = [f"M {M.name} {nv} {len(M.faces)} {M.nc}"]
    out += [f"V {h3(p)}" for p in M.verts]
    for f in M.faces:
        ap = h3(f.apex) if f.apex is not None else "-"
        out.append(f"F {f.left} {f.right} {len(f.ring)} {' '.join(map(str, f.ring))} {ap}")
    for i in range(nv + len(M.faces)):
        out.append("P " + " ".join(str(int(x)) for x in pert(i)))
    return "\n".join(out) + "\n"


class Tap:
    """The rule, recorded: the state the harness wrote between two steps, and every step's result."""

    def __init__(self, out):
        self.out, self.last = out, None

    def __call__(self, M, st, md):
        now = (st.cell, st.dir, st.entry)
        if self.last is not None and now != self.last:
            self.out.append(f"C {st.cell} {st.entry} {h3(st.dir)}")
        try:
            length, end = run.RULES[RULE](M, st, md)
        except today.Lost as e:
            self.out.append(f"S {h(md)} LOST {e.why}")
            raise
        etri = st.etri if st.etri is not None else (-1, -1)
        self.out.append(f"S {h(md)} {h(length)} {end} {st.cell} {st.entry} {etri[0]} {etri[1]} {h3(st.pos)} {int(st.fv)} {h(st.ft)}")
        self.last = (st.cell, st.dir, st.entry)
        return length, end


def walk_start(out, cell, P0, d):
    out.append(f"W {cell} {h3(P0)} {h3(d)}")


def run_kind_line(M, spec, out):
    """A line of `run.py`: the limits, and the scatter phase."""
    for c in spec["starts"]:
        tap = Tap(out)
        st = today.St(c, spec["P0"], spec["d"])
        walk_start(out, c, spec["P0"], spec["d"])
        if spec["scatter"] is not None:
            _, status, _, _ = run.run_ray(M, tap, st, stop_at_warped=True)
            if status != "stopped":
                continue
            st.dir = LN.scatter_dir(M, spec["scatter"])
            tap.last = None
            out.append(f"C {st.cell} {st.entry} {h3(st.dir)}")
        run.run_ray(M, tap, st, spec["limits"])


def bound_kind_line(M, spec, out):
    """A line of `bound.py`: mirrored at the boundary up to four times."""
    for c in spec["starts"]:
        tap = Tap(out)
        st = today.St(c, spec["P0"], spec["d"])
        walk_start(out, c, spec["P0"], spec["d"])
        zero = 0
        for leg in range(5):
            steps, status, _, _ = run.run_ray(M, tap, st)
            if not spec["reflect"] or status != "end":
                break
            f = st.entry
            if f == NONE or M.faces[f].right != NONE:
                break
            zero = zero + 1 if math.fsum(l for _, l in steps) <= 1e-9 else 0
            if zero >= 3:
                break
            n = M.faces[f].nrm
            st.dir = sub3(st.dir, mul3(n, 2.0 * dot3(st.dir, n)))
            st.cell, st.entry = M.faces[f].left, f


def task(a):
    g, w, o, a_n_run, a_n_bound = a
    M = build(g, w, o)
    case = f"{g}/{w}/{o}"
    out = [mesh_text(M)]
    count = 0
    if g in "abcd":
        for kind in LN.KINDS:
            for seed in (1, 2, 3):
                for i in range(a_n_run):
                    spec = LN.gen(M, case, seed, kind, i)
                    if spec is None:
                        continue
                    out.append(f"L run/{kind} {case} seed {seed} line {i}")
                    run_kind_line(M, spec, out)
                    count += 1
    for kind in LN.BOUND_KINDS:
        if kind in ("audit", "gate"):
            if g != "b" or o != "origin":
                continue
            fixed = LN.fixed_lines(M, kind)
            for i in range(len(fixed)):
                spec = LN.gen_bound(M, case, 0, kind, i)
                out.append(f"L bound/{kind} {case} seed 0 line {i}")
                bound_kind_line(M, spec, out)
                count += 1
            continue
        if kind.startswith("touch_hull"):
            if kind.split("/")[2] in ("inside", "enter") and (g not in LN.NONCONVEX or w == 0):
                continue
        elif kind.startswith("in_face") and g == "f" and w != 0:
            continue
        for i in range(a_n_bound):
            spec = LN.gen_bound(M, case, 1, kind, i)
            if spec is None:
                continue
            out.append(f"L bound/{kind} {case} seed 1 line {i}")
            bound_kind_line(M, spec, out)
            count += 1
    return "\n".join(out) + "\n", count


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--n-run", type=int, default=20)
    ap.add_argument("--n-bound", type=int, default=3)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--geoms", default="a,b,c,d,e,f")
    ap.add_argument("--warps", default="0," + ",".join(str(w) for w in WARPS))
    a = ap.parse_args()
    tasks = [(g, float(w), o, a.n_run, a.n_bound) for g in a.geoms.split(",") for w in a.warps.split(",") for o in ("origin", "offset")]
    total = 0
    with mp.Pool(a.jobs) as pool, open(a.out, "w") as f:
        for k, (text, n) in enumerate(pool.imap(task, tasks, chunksize=1)):
            f.write(text)
            total += n
            print(f"  {k + 1}/{len(tasks)} meshes, {total} lines", file=sys.stderr, flush=True)
    print(f"dumped {total} lines")
