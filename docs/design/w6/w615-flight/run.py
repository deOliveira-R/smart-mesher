#!/usr/bin/env python3
"""W6-15 PROTOA harness.  python3 run.py --quick          (a fixed subset, a few minutes on a laptop)
                         python3 run.py --full --jobs 8   (all cases, 3 seeds, 4,000 lines per case and seed)
                         python3 run.py --geoms a --warps 0.02 --seeds 1 --n 200 --rules today,flight
Every line is generated from a seed (lines.py), judged against the independent reference (reference.py), and run under
every rule. Output: a markdown table per geometry and line kind, the first failing line of each kind, and a JSON file."""
import argparse
import hashlib
import json
import multiprocessing as mp
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import build, WARPS, OFFSETS
from reference import reference, merge_thresh, locate_exact, selfcheck
import lines as LN
import today

RULES = {"today": today.step_today}
try:
    import flight
    RULES.update(flight.RULES)
except ImportError:
    pass


def run_ray(M, step, st, limits=(), max_steps=300, stop_at_warped=False):
    """Returns (steps, status, ncross, runs): runs = [(cum_start, cum_end, n)] of consecutive crossing steps of length
    <= 1e-9 (the sub-threshold steps between two kept chords), used to judge repeated zero-length steps."""
    steps, traveled, li, status, ncross = [], 0.0, 0, "cap", 0
    runs, cur = [], None
    for _ in range(max_steps):
        md = math.inf
        if li < len(limits):
            md = max(limits[li] - traveled, 0.0)
        cell = st.cell
        try:
            L, end = step(M, st, md)
        except today.Lost as e:
            status = "lost:" + e.why
            break
        steps.append((NONE if end in ("enter", "limit_out") else cell, L))  # NONE: travelled outside the mesh
        c0 = traveled
        traveled += L
        if end in ("limit", "limit_out"):
            li += 1
            continue
        ncross += 1
        if L <= 1e-9:
            if cur is None:
                cur = [c0, traveled, 0]
                runs.append(cur)
            cur[1] = traveled
            cur[2] += 1
        elif L > 1e-9:
            cur = None
        if end == "boundary":
            status = "end"
            break
        if stop_at_warped and st.entry in M.warped:  # by structure (at warp 0 the face is flat and the line still changes there)
            status = "stopped"
            break
    return steps, status, ncross, runs


def judge(M, ref, steps, status, ncross, runs, B):
    r = dict(lost=False, wrong=False, chord=False, chord2=False, repeat=False, err=0.0, info=None)
    if status != "end":
        r["lost"] = True
        r["repeat"] = status == "cap"
        r["info"] = status
        return r
    trk = merge_thresh(steps, 1e-9)
    # repeated zero-length steps: more consecutive sub-threshold crossings than the line has fan-triangle events there (+1)
    r["repeat"] = any(n > 1 + sum(1 for e in ref.evs if c0 - 1e-8 <= e <= c1 + 1e-8) for c0, c1, n in runs)
    if [c for c, _ in trk] != [c for c, _ in ref.seq]:
        r["wrong"] = True
        return r
    err = max([abs(a[1] - b[1]) for a, b in zip(trk, ref.seq)] + [0.0])
    r["err"] = err
    r["chord"] = err > B
    # conditioned bound: a position error of B moves a crossing at angle alpha to the surface by B / sin(alpha)
    r["chord2"] = err > B * max(1.0, 1.0 / ref.sinmin)
    return r


def line_hash(M, case, seed, kind, lo, hi):
    h = hashlib.sha256()
    for i in range(lo, hi):
        sp = LN.gen(M, case, seed, kind, i)
        if sp is not None:
            h.update(repr(([x.hex() for x in sp["P0"]], [x.hex() for x in sp["d"]], [float(x).hex() for x in sp["limits"]], sp["starts"])).encode())
    return h.hexdigest()


def fmt_seq(s):
    return [(c, float(f"{l:.6g}")) for c, l in s]


def one_line(M, spec, rules, B):
    """All rules on one generated line. Returns {rule: judgement} or a skip reason."""
    P0, d = spec["P0"], spec["d"]
    out = {}
    if spec["scatter"] is not None:
        d2 = LN.scatter_dir(M, spec["scatter"])
        ref1 = reference(M, P0, Line(P0, d).o2)
        wf = spec["wf"]
        cs = [c for c, _ in ref1.full]
        f = M.faces[wf]
        if ref1.onsurface or not any((a, b) in ((f.left, f.right), (f.right, f.left)) for a, b in zip(cs, cs[1:])):
            return "skip"
        for name, step in rules.items():
            st = today.St(spec["starts"][0], P0, d)
            s1, status, nc, _ = run_ray(M, step, st, stop_at_warped=True)
            if status != "stopped":
                out[name] = dict(lost=True, wrong=False, chord=False, chord2=False, repeat=False, err=0.0, info="phase1:" + status)
                continue
            st.dir = d2
            P1 = Line(st.pos, d2).o2
            ref = reference(M, st.pos, P1)
            if ref.onsurface or ref.ambig or not ref.last_outside:
                out[name] = "skip"  # for THIS rule only: the second line starts where this rule put the particle
                continue
            steps, status, nc, runs = run_ray(M, step, st)
            out[name] = judge(M, ref, steps, status, nc, runs, B)
            out[name]["ref"] = fmt_seq(ref.seq)
            out[name]["trk"] = fmt_seq(merge_thresh(steps, 1e-9))
        return out
    ref = reference(M, P0, Line(P0, d).o2)
    if ref.onsurface or ref.ambig or not ref.last_outside or not ref.seq:
        return "skip"
    for name, step in rules.items():
        worst = None
        nfail = 0
        for sc in spec["starts"]:
            st = today.St(sc, P0, d)
            s0 = list(STATS)
            steps, status, nc, runs = run_ray(M, step, st, spec["limits"])
            COST[name] = [a + b - c for a, b, c in zip(COST.get(name, [0] * 6), [len(steps)] + STATS, [0] + s0)]
            j = judge(M, ref, steps, status, nc, runs, B)
            j["start"] = sc
            nfail += bool(j["lost"] or j["wrong"] or j["chord"] or j["repeat"])
            j["ref"] = fmt_seq(ref.seq)
            j["trk"] = fmt_seq(merge_thresh(steps, 1e-9))
            if worst is None or (j["lost"], j["wrong"], j["repeat"], j["chord"], j["err"]) > (worst["lost"], worst["wrong"], worst["repeat"], worst["chord"], worst["err"]):
                worst = j
        worst["allfail"] = nfail == len(spec["starts"]) and len(spec["starts"]) > 1
        worst["ncand"] = len(spec["starts"])
        out[name] = worst
    return out


_MESH = {}
COST = {}  # per rule in this process: steps, edge-sign calls, exact fallbacks, perturbed calls, exact parameters, tie-break parameters


def set_libm(flag):
    LN.LIBM = flag


def get_mesh(g, w, o):
    k = (g, w, o)
    if k not in _MESH:
        _MESH[k] = build(g, w, o)
        selfcheck(_MESH[k])
    return _MESH[k]


def task(a):
    g, w, o, seed, kind, lo, hi, rule_names = a
    M = get_mesh(g, w, o)
    R = max(abs(x) for v in M.verts for x in v)
    B = 8 * EPS * max(R, 1.0)
    rules = {k: RULES[k] for k in rule_names}
    case = f"{g}/{w}/{o}"
    c_start = {k: list(v) for k, v in COST.items()}
    acc = {k: dict(lines=0, lost=0, wrong=0, chord=0, chord2=0, repeat=0, allfail=0, err=0.0, first=None, rskip=0) for k in rules}
    skipped = 0
    gen_none = 0
    lh = line_hash(M, case, seed, kind, lo, hi)
    for i in range(lo, hi):
        spec = LN.gen(M, case, seed, kind, i)
        if spec is None:
            gen_none += 1
            continue
        res = one_line(M, spec, rules, B)
        if res == "skip":
            skipped += 1
            continue
        for k, j in res.items():
            if j == "skip":
                acc[k]["rskip"] += 1
                continue
            a_ = acc[k]
            a_["lines"] += 1
            a_["lost"] += j["lost"]
            a_["wrong"] += j["wrong"]
            a_["chord"] += j["chord"]
            a_["chord2"] += j.get("chord2", False)
            a_["repeat"] += j["repeat"]
            a_["allfail"] += bool(j.get("allfail"))
            if not j["wrong"] and not j["lost"]:
                a_["err"] = max(a_["err"], j["err"])
            if (j["lost"] or j["wrong"] or j["chord"] or j["repeat"]) and a_["first"] is None:
                a_["first"] = dict(case=case, seed=seed, kind=kind, i=i, P0=spec["P0"], d=spec["d"], limits=spec["limits"],
                                   judgement={x: j.get(x) for x in ("lost", "wrong", "chord", "repeat", "err", "info", "start", "ref", "trk")})
    return (g, w, o, seed, kind, lo), acc, skipped, gen_none, B, {k: [a - b for a, b in zip(v, c_start.get(k, [0] * 6))] for k, v in COST.items()}, lh


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--full", action="store_true")
    ap.add_argument("--geoms", default="a,b,c,d")
    ap.add_argument("--warps", default=",".join(str(w) for w in WARPS))
    ap.add_argument("--offsets", default="origin,offset")
    ap.add_argument("--seeds", default="1,2,3")
    ap.add_argument("--n", type=int, default=4000, help="lines per case and seed")
    ap.add_argument("--rules", default=",".join(r for r in ("today", "flight1", "flight2", "flight2x") if r in RULES))
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--kinds", default=",".join(LN.KINDS))
    ap.add_argument("--out", default="")
    ap.add_argument("--libm", action="store_true", help="the line generators of W6-15 (they call libm), for comparison")
    a = ap.parse_args()
    LN.LIBM = a.libm
    if a.quick:  # --quick sets what the command line did not say (W6-16: `--quick --warps 0` used to run warp 0.02)
        dflt = {k: ap.get_default(k) for k in ("warps", "seeds", "n")}
        a.warps = "0.02" if a.warps == dflt["warps"] else a.warps
        a.seeds = "1" if a.seeds == dflt["seeds"] else a.seeds
        a.n = 220 if a.n == dflt["n"] else a.n
    geoms, warps, offs = a.geoms.split(","), [float(x) for x in a.warps.split(",")], a.offsets.split(",")
    seeds, kinds, rule_names = [int(x) for x in a.seeds.split(",")], a.kinds.split(","), a.rules.split(",")
    tasks = []
    for g in geoms:
        gk = [k for k in kinds if not (g == "a" and k in ("edge", "start_edge"))]  # (a) has no shared edge
        per = max(int(a.n * 1.1 / len(gk)) + 1, 1)  # generated per kind; judged lines are fewer (printed below)
        for w in warps:
            for o in offs:
                for s in seeds:
                    for k in gk:
                        for lo in range(0, per, 25):
                            tasks.append((g, w, o, s, k, lo, min(lo + 25, per), rule_names))
    t0 = time.time()
    results = []
    with mp.Pool(a.jobs, initializer=set_libm, initargs=(a.libm,)) as pool:
        for n, res in enumerate(pool.imap_unordered(task, tasks, chunksize=1)):
            results.append(res)
            if n % 50 == 0:
                print(f"  {n}/{len(tasks)} tasks, {time.time() - t0:.0f}s", file=sys.stderr, flush=True)
    # aggregate per (geometry, kind, rule)
    agg = {}
    firsts = {}
    cases = {}
    perseed = {}
    cost = {}
    rskip = {}
    LH = hashlib.sha256()
    results.sort(key=lambda x: x[0])  # not completion order: the output is a function of the arguments only
    for (g, w, o, s, k, _lo), acc, sk, gn, B, cs, lh in results:
        LH.update(lh.encode())
        for r, v in cs.items():
            cost[r] = [a + b for a, b in zip(cost.get(r, [0] * 6), v)]
        for r, v in acc.items():
            if r == rule_names[0]:
                perseed[(g, w, o, s)] = perseed.get((g, w, o, s), 0) + v['lines']
            x = agg.setdefault((g, k, r), dict(lines=0, lost=0, wrong=0, chord=0, chord2=0, repeat=0, allfail=0, err=0.0))
            for f in ("lines", "lost", "wrong", "chord", "chord2", "repeat", "allfail"):
                x[f] += v[f]
            rskip[r] = rskip.get(r, 0) + v["rskip"]
            x["err"] = max(x["err"], v["err"])
            c = cases.setdefault((g, w, o, r), dict(lines=0, lost=0, wrong=0, chord=0, chord2=0, repeat=0, allfail=0))
            for f in ("lines", "lost", "wrong", "chord", "chord2", "repeat", "allfail"):
                c[f] += v[f]
            if v["first"] and (g, k, r) not in firsts:
                firsts[(g, k, r)] = v["first"]
        x = agg.setdefault((g, k, "_skipped"), dict(n=0, gen_none=0))
        x["n"] += sk
        x["gen_none"] += gn
    rules = rule_names
    print(f"run time {time.time() - t0:.0f}s, jobs {a.jobs}", file=sys.stderr)
    print(f"\n# W6-15 PROTOA results (seeds {a.seeds}, n/case/seed {a.n}, warps {a.warps}, offsets {a.offsets}, geoms {a.geoms}, generators {'libm (W6-15)' if a.libm else 'libm-free'})\n")
    print("Columns per rule: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails\n")
    print("| geom | kind | " + " | ".join(rules) + " |")
    print("|---|---|" + "---|" * len(rules))
    tot = {r: dict(lines=0, lost=0, wrong=0, chord=0, chord2=0, repeat=0, allfail=0) for r in rules}
    for g in geoms:
        for k in kinds:
            row = []
            for r in rules:
                x = agg.get((g, k, r))
                if not x:
                    row.append("-")
                    continue
                for f in tot[r]:
                    tot[r][f] += x[f]
                row.append(f"{x['lines']} / {x['wrong']} / {x['lost']} / {x['repeat']} / {x['chord']} / {x['chord2']} / {x['err']:.2e}")
            print(f"| {g} | {k} | " + " | ".join(row) + " |")
    print("\nCost of the decisions (all steps of all runs, per step): edge-sign calls / exact-arithmetic fallbacks / fallbacks that hit an exact zero (perturbed) / exact crossing parameters / tie-break parameters on the perturbed surface")
    for r_ in rules:
        c_ = cost.get(r_)
        if c_ and c_[0]:
            print(f"- {r_}: {c_[0]} steps; " + " / ".join(f"{x / c_[0]:.2f}" for x in c_[1:]) + f" (totals {c_[1:]})")
    print("\nStarts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): "
          + "; ".join(f"{g}/{k}/{r}: {agg[(g, k, r)]['allfail']}" for g in geoms for k in kinds if k.startswith("start") for r in rules if (g, k, r) in agg and agg[(g, k, r)]["allfail"]))
    print("\nScatter lines a rule's own reference could not judge (second leg), per rule: " + ", ".join(f"{r}: {rskip.get(r, 0)}" for r in rules))
    print(f"\nJudged lines per (geometry, warp, offset, seed): min {min(perseed.values())}, max {max(perseed.values())}, cases x seeds {len(perseed)}")
    print("\nTotals: " + "; ".join(f"{r}: lines {t['lines']}, wrong {t['wrong']}, lost {t['lost']}, repeated {t['repeat']}, chord {t['chord']}, chord(info, conditioned bound) {t['chord2']}" for r, t in tot.items()))
    sk = {}
    for (g, k, r), x in agg.items():
        if r == "_skipped":
            sk[g] = (sk.get(g, (0, 0))[0] + x["n"], sk.get(g, (0, 0))[1] + x["gen_none"])
    print("Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): "
          + ", ".join(f"{g}: {a_} ref-skipped, {b_} not generated" for g, (a_, b_) in sk.items()))
    print("\n## First failing line per (geometry, kind, rule)\n")
    for key in sorted(firsts):
        print(f"- {key}: {json.dumps(firsts[key], default=str)}")
    print(f"\nlines sha256 {LH.hexdigest()}")
    if a.out:
        with open(a.out, "w") as fh:
            json.dump(dict(agg={"|".join(map(str, k)): v for k, v in agg.items()}, cases={"|".join(map(str, k)): v for k, v in cases.items()},
                           firsts={"|".join(k): v for k, v in firsts.items()}, args=vars(a)), fh, default=str, indent=1)


if __name__ == "__main__":
    main()
