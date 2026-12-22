#!/usr/bin/env python3
"""W6-16 BOUND: the flight-line rule at the boundary of the mesh.   python3 bound.py --quick
                                                                  python3 bound.py --jobs 8 > bound.md
Kinds: start_boundary (starts ON a boundary face), enter_outside (starts outside the hull), reflect (mirrored at the
boundary, up to 4 times), audit (the 1,728 lines of the W6-13 audit) and gate (the cases of graze_accept.rs), the last two
judged against the reference and not only on "ended". The lines come from `lines.py` (no libm). The judge is the reference
of `reference.py` (exact rationals, no edge sign, no perturbation, no tolerance); a line that runs INSIDE a fan triangle is
judged by the ADMISSIBLE cells (the cells on either side of the surface), never skipped. A line fails if ANY candidate
start cell fails. The output holds no time and no job count, and ends with hashes of the lines and of the results."""
import argparse
import hashlib
import math
import multiprocessing as mp
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import build, WARPS
from reference import reference, merge_thresh, locate_exact, selfcheck, surface_stretches, gap_of
import lines as LN
import today
import run

DELTA = Fr(1, 2 ** 200)
AROUND = [(sx * a, sy * b, sz * c) for a, b, c in ((3, 5, 7), (7, 3, 5), (5, 7, 3))
          for sx in (1, -1) for sy in (1, -1) for sz in (1, -1)]
RULES = ["today", "flight2x_w615", "flight2x"]
MAX_LEGS = 5  # a reflect line: the first leg and up to four mirrored ones


# ---- the judge for a line that runs inside a surface --------------------------------------------------------------

def admissible(M, o, d, m, stretches):
    """The cells touching the point o + m d: the cells of the points 2^-200 off it in 24 generic directions (only for a
    point inside a surface; elsewhere the cell is that of the point itself)."""
    p = (o[0] + m * d[0], o[1] + m * d[1], o[2] + m * d[2])
    if not any(a <= m <= b for a, b, t in stretches):
        return {locate_exact(M, p)}
    out = set()
    for w in AROUND:
        try:
            out.add(locate_exact(M, tuple(p[i] + DELTA * w[i] for i in range(3))))
        except ArithmeticError:
            pass
    return out


def adm_reference(M, P0, P1):
    """(intervals [(x0, x1, admissible cells)] in length units, critical lengths) or None if a chord is within a factor 2
    of 1e-9."""
    o = frs(P0)
    d = (Fr(P1[0]) - o[0], Fr(P1[1]) - o[1], Fr(P1[2]) - o[2])
    dn = math.sqrt(float(dot3(d, d)))
    stretches = surface_stretches(M, o, d)
    crit = set()
    for a, b, t in stretches:
        crit.update(s for s in (a, b) if s > 0)
    for fi, j, t in M.all_tris:
        nd = dot3(t.n, d)
        if nd == 0:
            continue
        s = dot3(t.n, sub3(t.A, o)) / nd
        if s <= 0:
            continue
        h = (o[0] + s * d[0], o[1] + s * d[1], o[2] + s * d[2])
        if all(dot3(cross3(sub3(Q, P), sub3(h, P)), t.n) >= 0 for P, Q in ((t.A, t.B), (t.B, t.C), (t.C, t.A))):
            crit.add(s)
    pts = [Fr(0)] + sorted(crit)
    pts.append(pts[-1] + 1)
    iv = []
    for a, b in zip(pts, pts[1:]):
        if 0.5e-9 <= float(b - a) * dn <= 2e-9:
            return None
        iv.append((float(a) * dn, float(b) * dn, admissible(M, o, d, (a + b) / 2, stretches)))
    return iv, [float(s) * dn for s in pts[:-1]]


def judge_adm(iv, crit, steps, status, B):
    r = dict(lost=status != "end", wrong=False, chord=False, repeat=status == "cap", midend=False)
    if r["lost"]:
        return r
    total = 0.0
    spans = []
    for c, l in steps:
        spans.append((total, total + l, c))
        total += l
    for x0, x1, adm in iv:
        if x1 - x0 <= 1e-9:
            continue
        mid = (x0 + x1) / 2
        cell = next((c for a, b, c in spans if a <= mid < b), None)
        if cell is None:  # the ray has ended before this point: the outside must be admissible here; nothing after counts
            r["wrong"] = NONE not in adm
            break
        if cell not in adm:
            r["wrong"] = True
            break
    # every change of cell of the walk lies on a critical point of the line. A change elsewhere is a chord failure.
    # `midface` is a DIAGNOSIS, not a verdict: every such change is between two cells that are both admissible there, i.e.
    # the walk changes sides in the middle of a face the line runs in.
    kept = merge_thresh([s for s in steps if s[0] != NONE], 1e-9)
    x = gap_of(steps) if kept else 0.0
    mid = []
    for (c, l), (c2, _) in zip(kept, kept[1:]):
        x += l
        if min(abs(x - y) for y in crit) > B + 1e-9:
            r["chord"] = True
            mid.append(any(x0 < x < x1 and c in adm and c2 in adm for x0, x1, adm in iv))
    r["midface"] = bool(mid) and all(mid) and not r["wrong"]
    # the changes to and from the OUTSIDE lie on a critical point too (same bound): where the ray enters the mesh (after
    # travelling outside) and where it ENDS. Without this a walk that stops in the middle of a face the line runs in passes:
    # both the cell and the outside are admissible there.
    off = lambda x: min(abs(x - y) for y in crit) > B + 1e-9
    r["midout"] = off(math.fsum(l for _, l in steps))  # ENDS away from a critical point
    r["midin"] = bool(kept) and off(gap_of(steps))     # ENTERS away from a critical point
    r["midend"] = r["midout"] or r["midin"]
    return r


# ---- one leg, one line --------------------------------------------------------------------------------------------

def get_ref(M, cache, o, d):
    k = (o, d)
    if k not in cache:
        P1 = Line(o, d).o2
        ref = reference(M, o, P1)
        if ref.insurface:
            ref = ("adm", adm_reference(M, o, P1))
        cache[k] = ref
    return cache[k]


def judge_leg(ref, steps, status, ncross, runs, B):
    inside = [s for s in steps if s[0] != NONE]
    r = dict(lost=False, wrong=False, chord=False, repeat=False, info=None, err=0.0)
    if status != "end":
        r.update(lost=True, repeat=status == "cap", info=status)
        return r
    trk = merge_thresh(inside, 1e-9)
    r["repeat"] = any(n > 1 + sum(1 for e in ref.evs if c0 - 1e-8 <= e <= c1 + 1e-8) for c0, c1, n in runs)
    if [c for c, _ in trk] != [c for c, _ in ref.seq]:
        r["wrong"] = True
        return r
    if not ref.full:  # the line is never inside: the ray must end AT ONCE
        r["chord"] = math.fsum(l for _, l in steps) > 1e-9
        return r
    if ref.seq:
        err = max(abs(a[1] - b[1]) for a, b in zip(trk, ref.seq))
        err = max(err, abs(gap_of(steps) - ref.gap))  # the distance travelled outside before the first chord
        r["err"] = err
        r["chord"] = err > B
    return r


def failed(j):
    return j["lost"] or j["wrong"] or j["chord"] or j["repeat"] or j.get("midend", False)


def walk_line(M, spec, rule, cell, B, cache):
    """One ray from `cell`, mirrored at the boundary if spec['reflect']. Returns (judgement, legs, adm) or 'skip'."""
    st = today.St(cell, spec["P0"], spec["d"])
    step = run.RULES[rule]
    zero_legs, adm = 0, False
    for leg in range(MAX_LEGS):
        o, d = st.pos, st.dir
        ref = get_ref(M, cache, o, d)
        steps, status, nc, runs = run.run_ray(M, step, st)
        steps = list(steps)
        # today's step returns the PARAMETER as length, and d of an `exact` line is not a unit vector. `flight2x` and
        # `flight2x_w615` ARE today's step on a mesh with only planar faces (warp 0), so their lengths are scaled there too
        if spec.get("scale") and (rule == "today" or (rule in ("flight2x_w615", "flight2x") and not M.any_nonplanar)):
            steps = [(c, l * norm3(d)) for c, l in steps]
            runs = [(c0 * norm3(d), c1 * norm3(d), n) for c0, c1, n in runs]
        if isinstance(ref, tuple):
            if ref[1] is None:
                return "skip"
            adm = True
            j = judge_adm(ref[1][0], ref[1][1], steps, status, B)
            j.update(info=status if status != "end" else None, err=0.0, short=0.0)
        else:
            if ref.ambig:
                return "skip"
            j = judge_leg(ref, steps, status, nc, runs, B)
            # track length lost by a ray that ENDS: the reference's length in the mesh minus the walk's
            miss = ref.total - math.fsum(l for c, l in steps if c != NONE) if status == "end" else 0.0
            j["short"] = miss if miss > 1e-9 else 0.0
        if "q" in spec:  # a `touch_hull` line: did the walk END at the touch point?
            j["attouch"] = status == "end" and abs(math.fsum(l for _, l in steps) - norm3(sub3(spec["q"], spec["P0"]))) <= 1e-9
        j.update(start=cell, leg=leg, o=o, d=d, trk=run.fmt_seq(merge_thresh(steps, 1e-9)),
                 ref="admissible" if isinstance(ref, tuple) else run.fmt_seq(ref.seq))
        if failed(j) or not spec["reflect"] or status != "end":
            break
        f = st.entry
        if f == NONE or M.faces[f].right != NONE:
            break
        zero_legs = zero_legs + 1 if math.fsum(l for _, l in steps) <= 1e-9 else 0
        if zero_legs >= 3:
            j["repeat"] = True  # bouncing at a point without advancing
            j["info"] = "corner bounce"
            break
        # as step_once: the cell is kept, entered_via = the boundary face, d - 2 (d.n) n with the face plane, not renormalised
        n = M.faces[f].nrm
        st.dir = sub3(st.dir, mul3(n, 2.0 * dot3(st.dir, n)))
        st.cell, st.entry = M.faces[f].left, f
    return j, leg + 1, adm


_MESH = {}


def get_mesh(g, w, o):
    k = (g, w, o)
    if k not in _MESH:
        _MESH[k] = build(g, w, o)
        selfcheck(_MESH[k])
    return _MESH[k]


def task(a):
    g, w, o, seed, kind, lo, hi, rules = a
    M = get_mesh(g, w, o)
    R = max(abs(x) for v in M.verts for x in v)
    B = 8 * EPS * max(R, 1.0)
    case = f"{g}/{w}/{o}"
    acc = {r: dict(lines=0, fail=0, lost=0, wrong=0, chord=0, repeat=0, midend=0, skip=0, adm=0, midface=0, short=0, attouch=0, midin=0, midout=0, missing=0.0,
                   first=None) for r in rules}
    gen_none = 0
    h = hashlib.sha256()
    for i in range(lo, hi):
        spec = LN.gen_bound(M, case, seed, kind, i)
        if spec is None:
            gen_none += 1
            continue
        h.update(repr(([x.hex() for x in spec["P0"]], [x.hex() for x in spec["d"]], spec["starts"])).encode())
        cache = {}
        for rule in rules:
            worst, skip, adm, midend, miss = None, False, False, False, 0.0
            midin = midout = False
            for c in spec["starts"]:
                res = walk_line(M, spec, rule, c, B, cache)
                if res == "skip":
                    skip = True
                    continue
                j, legs, am = res
                adm |= am
                midend |= j.get("midend", False)  # over ANY start cell, as `fail`
                miss = max(miss, j["short"])
                midin |= j.get("midin", False)
                midout |= j.get("midout", False)
                key = (failed(j), j["lost"], j["wrong"], j["repeat"], j["chord"], j.get("midend", False))
                if worst is None or key > worst[0]:
                    worst = (key, j)
            x = acc[rule]
            if worst is None or (skip and not worst[0][0]):
                x["skip"] += 1
                continue
            j = worst[1]
            x["lines"] += 1
            x["adm"] += adm
            x["fail"] += failed(j)
            x["attouch"] += failed(j) and bool(j.get("attouch"))
            x["midend"] += midend
            x["midin"] += midin
            x["midout"] += midout
            x["short"] += miss > 0
            x["missing"] = max(x["missing"], miss)
            x["midface"] += bool(j.get("midface"))
            for f in ("lost", "wrong", "chord", "repeat"):
                x[f] += bool(j[f])
            if failed(j) and x["first"] is None:
                x["first"] = dict(case=case, seed=seed, kind=kind, i=i, P0=spec["P0"], d=spec["d"], start=j["start"],
                                  leg=j["leg"], leg_o=j["o"], leg_d=j["d"], what=[f for f in ("lost", "wrong", "chord", "repeat", "midend") if j.get(f)],
                                  info=j["info"], err=j["err"], ref=j["ref"], trk=j["trk"])
    return a, acc, gen_none, h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--geoms", default="a,b,c,d,e,f")
    ap.add_argument("--warps", default=",".join(str(w) for w in WARPS))
    ap.add_argument("--offsets", default="origin,offset")
    ap.add_argument("--seeds", default="1,2,3")
    ap.add_argument("--n", type=int, default=40, help="lines per case, seed and sub-kind")
    ap.add_argument("--kinds", default=",".join(LN.BOUND_KINDS))
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--rules", default=",".join(RULES))
    a = ap.parse_args()
    if a.quick:  # sets what the command line did not say
        a.warps = "0.02" if a.warps == ap.get_default("warps") else a.warps
        a.seeds = "1" if a.seeds == ap.get_default("seeds") else a.seeds
        a.n = 3 if a.n == ap.get_default("n") else a.n
    geoms, warps = a.geoms.split(","), [float(x) for x in a.warps.split(",")]
    seeds, kinds, offs = [int(x) for x in a.seeds.split(",")], a.kinds.split(","), a.offsets.split(",")
    tasks = []
    rules = tuple(a.rules.split(","))
    for g in geoms:
        for w in warps:
            for o in offs:
                for k in kinds:
                    if k in ("audit", "gate"):
                        if g == "b" and o == "origin" and seeds:
                            n = len(LN.fixed_lines(build(g, w, o), k))
                            tasks += [(g, w, o, 0, k, lo, min(lo + 50, n), rules) for lo in range(0, n, 50)]
                        continue
                    if k.startswith("touch_hull"):
                        # a contact from inside needs a hull that is not convex: (e), (f), warped. `graze`, `cross`: every mesh
                        if k.split("/")[2] in ("inside", "enter") and (g not in LN.NONCONVEX or w == 0):
                            continue
                    elif g == "f":  # (f) carries the `touch_hull` lines only
                        continue
                    for s in seeds:
                        tasks.append((g, w, o, s, k, 0, a.n, rules))
    with mp.Pool(a.jobs) as pool:
        results = []
        for n, res in enumerate(pool.imap_unordered(task, tasks, chunksize=1)):
            results.append(res)
            if n % 200 == 0:
                print(f"  {n}/{len(tasks)} tasks", file=sys.stderr, flush=True)
    results.sort(key=lambda x: x[0])
    agg, tot, firsts, none, hulls = {}, {}, {}, {}, {}
    hl = hashlib.sha256()
    fields = ("lines", "fail", "lost", "wrong", "chord", "repeat", "midend", "skip", "adm", "midface", "short", "attouch", "midin", "midout")
    for (g, w, o, s, k, lo, hi, _r), acc, gn, h in results:
        hl.update(h.encode())
        none[k] = none.get(k, 0) + gn
        for r, v in acc.items():
            for key, table in (((k, r), agg), ((g, r), tot), (("all", r), tot)):
                x = table.setdefault(key, dict(dict.fromkeys(fields, 0), missing=0.0))
                for f in fields:
                    x[f] += v[f]
                x["missing"] = max(x["missing"], v["missing"])
            part, first = k.split("/")[0], k.split("/")[0]
            if part == "touch_hull":  # apart by contact and by hull: (a) to (d) convex, (e) and (f) not
                hull = "e,f" if g in LN.NONCONVEX else "a-d"
                first = f"touch_hull {k.split('/')[2]} {hull}"
                x = hulls.setdefault((k.split("/")[2], k.split("/")[3], hull, r), dict(dict.fromkeys(fields, 0), missing=0.0))
                for f in fields:
                    x[f] += v[f]
                x["missing"] = max(x["missing"], v["missing"])
            if v["first"] and (first, r) not in firsts:
                firsts[(first, r)] = v["first"]
    cell = lambda x: "-" if not x or not (x["lines"] or x["skip"]) else (
        f"{x['lines']} / {x['fail']} / {x['lost']} / {x['wrong']} / {x['chord']} / {x['repeat']} / {x['midend']} / {x['skip']} / {x['adm']}")
    out = [f"# W6-16 BOUND results (geoms {a.geoms}, warps {a.warps}, offsets {a.offsets}, seeds {a.seeds}, n {a.n})", "",
           "Each cell: judged lines / FAILING lines (any of the next five) / lost / wrong cell / chord (or outside distance) off / "
           "repeated / lines in a surface that END or ENTER away from a critical point / skipped (reference only: a chord within a "
           "factor 2 of 1e-9) / of the judged, lines that run inside a surface (admissible cells).", "",
           "| kind | " + " | ".join(rules) + " | not generated |", "|---|" + "---|" * (len(rules) + 1)]
    for k in kinds:
        out.append(f"| {k} | " + " | ".join(cell(agg.get((k, r))) for r in rules) + f" | {none.get(k, 0)} |")
    out += ["", "| geometry | " + " | ".join(rules) + " |", "|---|" + "---|" * len(rules)]
    for g in geoms + ["all"]:
        out.append(f"| {g} | " + " | ".join(cell(tot.get((g, r))) for r in rules) + " |")
    out += ["", "Chord failures that are only a change of side in the middle of a face the line runs in (both cells admissible), of all chord failures: "
            + ", ".join(f"{r}: {tot.get(('all', r), {}).get('midface', 0)} of {tot.get(('all', r), {}).get('chord', 0)}" for r in rules)]
    out += ["", "Rays that END with less length in the mesh than the reference (lines that run in no surface; any start cell): "
            + ", ".join(f"{r}: {tot.get(('all', r), {}).get('short', 0)} (most missing {tot.get(('all', r), {}).get('missing', 0.0):.6g})"
                        for r in rules)]
    out += ["", "Of the lines in a surface away from a critical point: END there / ENTER there (a line may do both): "
            + ", ".join(f"{r}: {tot.get(('all', r), {}).get('midout', 0)} / {tot.get(('all', r), {}).get('midin', 0)}" for r in rules)]
    touch = [k for k in kinds if k.startswith("touch_hull") and any((k, r) in agg for r in rules)]
    if touch:
        out += ["", "`touch_hull` lines (`inside`, `enter`: geometries e and f; `graze`, `cross`: every geometry): judged / failing / "
                "of the failing, ENDED at the hull point / rays that lost track length (most missing)", "", "| kind | " + " | ".join(rules) + " |", "|---|" + "---|" * len(rules)]
        sums = {}
        for k in touch + [None]:
            row = []
            for r in rules:
                x = agg.get((k, r)) if k else sums.get(r)
                if x is None:
                    row.append("-")
                    continue
                if k:
                    y = sums.setdefault(r, dict(dict.fromkeys(fields, 0), missing=0.0))
                    for f in fields:
                        y[f] += x[f]
                    y["missing"] = max(y["missing"], x["missing"])
                row.append(f"{x['lines']} / {x['fail']} / {x['attouch']} / {x['short']} ({x['missing']:.4g})")
            out.append(f"| {k or 'all touch_hull'} | " + " | ".join(row) + " |")
        out += ["", "The same by hull: (a) to (d) are convex, (e) and (f) are not", "",
                "| contact, how, geometries | " + " | ".join(rules) + " |", "|---|" + "---|" * len(rules)]
        for c, how, hull in sorted({key[:3] for key in hulls}):
            row = []
            for r in rules:
                x = hulls.get((c, how, hull, r))
                row.append("-" if x is None else f"{x['lines']} / {x['fail']} / {x['attouch']} / {x['short']} ({x['missing']:.4g})")
            out.append(f"| {c}, {how}, {hull} | " + " | ".join(row) + " |")
    out += ["", "## First failing line per (kind, rule)", ""]
    for key in sorted(firsts):
        out.append(f"- {key}: {firsts[key]}")
    text = "\n".join(out)
    print(text)
    print(f"\nlines sha256 {hl.hexdigest()}\nresults sha256 {hashlib.sha256(text.encode()).hexdigest()}")


if __name__ == "__main__":
    main()
