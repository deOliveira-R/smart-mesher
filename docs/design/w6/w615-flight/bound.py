#!/usr/bin/env python3
"""W6-16 BOUND: the flight-line rule at the boundary of the mesh.   python3 bound.py --quick
                                                                  python3 bound.py --jobs 8 > bound.md
Kinds: start_boundary (starts ON a boundary face), enter_outside (starts outside the hull), reflect (mirrored at the
boundary, up to 4 times), audit (the 1,728 lines of the W6-13 audit) and gate (the cases of graze_accept.rs), the last two
judged against the reference and not only on "ended". The lines come from `lines.py` (no libm). The judge is the reference
of `reference.py` (exact rationals, no edge sign, no perturbation, no tolerance); a line that runs INSIDE a fan triangle is
judged by the ADMISSIBLE cells (the cells on either side of the surface), never skipped. A line fails if ANY candidate
start cell fails. The output holds no time and no job count, and ends with hashes of the lines and of the results.

Every geometry carries every kind, except: `audit`, `gate` (geometry (b)), contacts from inside (hull not convex: (e), (f))
and `in_face` on a warped (f) (no planar face there). Every `start_boundary` line is also classed by EXACT geometry: is the
line in a cell or outside just before and just after its start (`start_class`). `--save F` writes the raw results,
`--merge F G ...` prints the report of several saved parts as one run would (the parts split by `--geoms`, in order).
`--quick` (n 3) may show no failure where the full run has many: a quick zero is not a result."""
import argparse
import hashlib
import math
import multiprocessing as mp
import os
import pickle
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from core import *
from geoms import build, WARPS
from reference import reference, merge_thresh, locate_exact, selfcheck, surface_stretches, gap_of
import lines as LN
import today
import run
import flight as FL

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
    return j["lost"] or j["wrong"] or j["chord"] or j["repeat"] or j.get("midend", False) or j.get("noface", False)


def start_class(M, P0, d):
    """(before, after, events) of a line that starts on the boundary. before / after: 'cell' or 'out' at 2^-30 of the
    segment behind and ahead of the start (exact `locate_exact`), 'surface' where the point lies in a surface. events: the
    boundary crossings at parameter 0 exactly, behind and ahead in the rule's perturbed order, E entering, L leaving
    (a DIAGNOSIS: no count of the judge depends on it)."""
    ln = Line(P0, d)
    ln.sos = True

    def at(z):
        try:
            return "out" if locate_exact(M, LN._at(ln.of, ln.dex, z)) == NONE else "cell"
        except ArithmeticError:
            return "surface"

    zero = [e for e in FL.boundary_events(M, ln) if e.s == 0]
    word = lambda behind: "".join("L" if e.out else "E" for e in zero if bool(FL.behind_start(M, ln, e)) == behind)
    return at(-LN.TINY), at(LN.TINY), f"behind {word(True) or '-'}, ahead {word(False) or '-'}"


def tri_normal(M, f, p):
    """Unit normal of the fan triangle of face f nearest to p, on the side of the face normal (the mirror diagnosis)."""
    t = min(M.faces[f].tris, key=lambda t: norm3(sub3(p, LN.closest_on_triangle(p, *t.pts))))
    n = unit3(cross3(sub3(t.pts[1], t.pts[0]), sub3(t.pts[2], t.pts[0])))
    return n if dot3(n, M.faces[f].nrm) > 0 else mul3(n, -1.0)


def walk_line(M, spec, rule, cell, B, cache, tri_mirror=False, max_legs=MAX_LEGS, zero_limit=3):
    """One ray from `cell`, mirrored at the boundary if spec['reflect']. Returns (judgement, legs, adm) or 'skip'.
    tri_mirror, max_legs, zero_limit: diagnosis only (mirrordiag.py): mirror about the triangle that is hit, not the face's
    mean plane; walk further than the judge does. A reflect leg that ends with no boundary face has no wall to be mirrored
    on: the reflected ray is dropped, which fails (`noface`)."""
    st = today.St(cell, spec["P0"], spec["d"])
    step = run.RULES[rule]
    zero_legs, adm = 0, False
    for leg in range(max_legs):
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
        j["nofaceray"] = status == "end" and st.entry == NONE and bool(steps) and steps[-1][0] != NONE
        j.update(start=cell, leg=leg, o=o, d=d, trk=run.fmt_seq(merge_thresh(steps, 1e-9)),
                 ref="admissible" if isinstance(ref, tuple) else run.fmt_seq(ref.seq))
        if failed(j) or not spec["reflect"] or status != "end":
            break
        f = st.entry
        if f == NONE or M.faces[f].right != NONE:
            j["noface"] = True
            j["info"] = "no face to mirror on"
            break
        zero_legs = zero_legs + 1 if math.fsum(l for _, l in steps) <= 1e-9 else 0
        if zero_legs >= zero_limit:
            j["repeat"] = True  # bouncing at a point without advancing
            j["info"] = "corner bounce"
            break
        # as step_once: the cell is kept, entered_via = the boundary face, d - 2 (d.n) n with the face plane, not renormalised
        n = tri_normal(M, f, st.pos) if tri_mirror else M.faces[f].nrm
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
    acc = {r: dict(lines=0, fail=0, lost=0, wrong=0, chord=0, repeat=0, midend=0, skip=0, adm=0, midface=0, short=0, attouch=0, midin=0, midout=0, leave=0, noface=0, nofaceray=0, missing=0.0,
                   first=None) for r in rules}
    gen_none = 0
    starts = {}  # (before, after, events) -> {rule: [judged, failing, rays short of length]}
    h = hashlib.sha256()
    for i in range(lo, hi):
        spec = LN.gen_bound(M, case, seed, kind, i)
        if spec is None:
            gen_none += 1
            continue
        h.update(repr(([x.hex() for x in spec["P0"]], [x.hex() for x in spec["d"]], spec["starts"])).encode())
        cache = {}
        cls = start_class(M, spec["P0"], spec["d"]) if kind.startswith("start_boundary") else None
        for rule in rules:
            worst, skip, adm, midend, miss = None, False, False, False, 0.0
            midin = midout = noface = nofaceray = False
            for c in spec["starts"]:
                res = walk_line(M, spec, rule, c, B, cache)
                if res == "skip":
                    skip = True
                    continue
                j, legs, am = res
                adm |= am
                midend |= j.get("midend", False)  # over ANY start cell, as `fail`
                miss = max(miss, j["short"])
                noface |= j.get("noface", False)
                nofaceray |= j.get("nofaceray", False)
                midin |= j.get("midin", False)
                midout |= j.get("midout", False)
                key = (failed(j), j["lost"], j["wrong"], j["repeat"], j["chord"], j.get("midend", False), j.get("noface", False))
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
            x["noface"] += noface
            x["nofaceray"] += nofaceray
            x["midin"] += midin
            x["midout"] += midout
            x["short"] += miss > 0
            if cls:
                y = starts.setdefault(cls, {}).setdefault(rule, [0, 0, 0])
                y[0] += 1
                y[1] += failed(j)
                y[2] += miss > 0
                x["leave"] += failed(j) and cls[:2] == ("cell", "out")
            x["missing"] = max(x["missing"], miss)
            x["midface"] += bool(j.get("midface"))
            for f in ("lost", "wrong", "chord", "repeat"):
                x[f] += bool(j[f])
            if failed(j) and x["first"] is None:
                x["first"] = dict(case=case, seed=seed, kind=kind, i=i, P0=spec["P0"], d=spec["d"], start=j["start"],
                                  leg=j["leg"], leg_o=j["o"], leg_d=j["d"], what=[f for f in ("lost", "wrong", "chord", "repeat", "midend", "noface") if j.get(f)],
                                  info=j["info"], err=j["err"], ref=j["ref"], trk=j["trk"])
    return a, acc, gen_none, h.hexdigest(), starts


def class_rows(table, fields, rows, rules, key):
    """Sum the per-kind counts of `table[(key[0], kind, rule)]` into the classes of CLASSES, and a total row."""
    out, total = [], {}
    for name, pre, suf in CLASSES + [("all", "", "")]:
        cells = []
        for r in rules:
            if name == "all":
                x = total.get(r)
            else:
                x = None
                for k in rows:
                    if k.startswith(pre) and k.endswith(suf) and (key[0], k, r) in table:
                        x = x or dict.fromkeys(fields, 0)
                        t = total.setdefault(r, dict.fromkeys(fields, 0))
                        for f in fields:
                            x[f] += table[(key[0], k, r)][f]
                            t[f] += table[(key[0], k, r)][f]
            cells.append("-" if not x else f"{x['lines']} / {x['fail']} ({x['lost']} / {x['wrong']} / {x['chord']} / {x['repeat']} / "
                         f"{x['midend']} / {x['noface']}); left {x['leave']}")
        if any(c != "-" for c in cells):
            out.append(f"| {name} | " + " | ".join(cells) + " |")
    return out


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
    ap.add_argument("--save", help="write the raw results to this file")
    ap.add_argument("--merge", nargs="+", help="print the report of saved results instead of running")
    a = ap.parse_args()
    if a.merge:
        parts = [pickle.load(open(f, "rb")) for f in a.merge]
        head = parts[0][0]
        head["geoms"] = ",".join(p[0]["geoms"] for p in parts)
        for p in parts[1:]:
            if {k: v for k, v in p[0].items() if k != "geoms"} != {k: v for k, v in head.items() if k != "geoms"}:
                sys.exit("parts made with different arguments")
        return report(head, [r for p in parts for r in p[1]])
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
                    elif k.startswith("in_face") and g == "f" and w != 0:  # a warped (f) has no planar face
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
    head = {k: getattr(a, k) for k in ("geoms", "warps", "offsets", "seeds", "n", "kinds", "rules")}
    if a.save:
        with open(a.save, "wb") as f:
            pickle.dump((head, results), f)
    report(head, results)


CLASSES = [("start_boundary, inward", "start_boundary/", "/in"), ("start_boundary, tangent", "start_boundary/", "/tan"),
           ("start_boundary, tangent + tilt", "start_boundary/", "/tantilt"), ("start_boundary, outward", "start_boundary/", "/out"),
           ("enter_outside (aim, graze)", "enter_outside/", ""), ("reflect", "reflect/", ""), ("in_face", "in_face/", ""),
           ("audit", "audit", ""), ("gate", "gate", "")]


def report(head, results):
    geoms = head["geoms"].split(",")
    kinds, rules = head["kinds"].split(","), tuple(head["rules"].split(","))
    results.sort(key=lambda x: x[0])
    agg, tot, firsts, none, hulls = {}, {}, {}, {}, {}
    hl = hashlib.sha256()
    fields = ("lines", "fail", "lost", "wrong", "chord", "repeat", "midend", "skip", "adm", "midface", "short", "attouch", "midin", "midout", "leave", "noface", "nofaceray")
    split, stab = {}, {}  # per kind on (a)-(e) and on (f); the start classes
    for (g, w, o, s, k, lo, hi, _r), acc, gn, h, starts in results:
        hl.update(h.encode())
        none[k] = none.get(k, 0) + gn
        where = "f" if g == "f" else "a-e"
        for cls, byrule in starts.items():
            x = stab.setdefault((where,) + cls, {})
            for r, v in byrule.items():
                y = x.setdefault(r, [0, 0, 0])
                for i in range(3):
                    y[i] += v[i]
        for r, v in acc.items():
            x = split.setdefault((where, k, r), dict(dict.fromkeys(fields, 0), missing=0.0))
            for f in fields:
                x[f] += v[f]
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
            if v["first"] and part != "touch_hull":
                first = f"{k} (f)" if g == "f" else k.split("/")[0]
            if v["first"] and (first, r) not in firsts:
                firsts[(first, r)] = v["first"]
    cell = lambda x: "-" if not x or not (x["lines"] or x["skip"]) else (
        f"{x['lines']} / {x['fail']} / {x['lost']} / {x['wrong']} / {x['chord']} / {x['repeat']} / {x['midend']} / {x['noface']} / {x['skip']} / {x['adm']}")
    out = [f"# W6-16 BOUND results (geoms {head['geoms']}, warps {head['warps']}, offsets {head['offsets']}, seeds {head['seeds']}, n {head['n']})", "",
           "Each cell: judged lines / FAILING lines (any of the next six) / lost / wrong cell / chord (or outside distance) off / "
           "repeated / lines in a surface that END or ENTER away from a critical point / reflected lines with no face to mirror on / skipped (reference only: a chord within a "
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
    out += ["", "Rays that end with NO boundary face reported (any start cell; a ray outside the mesh has none to report; fails only "
            "on a reflected line, in the column above), by kind: "
            + "; ".join(f"{r}: " + (", ".join(f"{k} {agg[(k, r)]['nofaceray']}" for k in kinds if agg.get((k, r), {}).get('nofaceray')) or "none")
                        for r in rules)]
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
    for where in ("a-e", "f"):
        rows = [k for k in kinds if any((where, k, r) in split for r in rules) and not k.startswith("touch_hull")]
        if not rows:
            continue
        out += ["", f"Geometries {where}, per class. Each cell: judged / FAILING (lost / wrong cell / chord or outside distance off / "
                "repeated / ends or enters mid-face / no face to mirror on); of the failing, `left` = the mesh is just behind the start and the outside just ahead",
                "", "| class | " + " | ".join(rules) + " |", "|---|" + "---|" * len(rules)]
        out += class_rows(split, fields, rows, rules, (where,))
    both = {}
    for (where, k, r), v in split.items():
        x = both.setdefault((k, r), dict(dict.fromkeys(fields, 0), missing=0.0))
        for f in fields:
            x[f] += v[f]
    rows = [k for k in kinds if not k.startswith("touch_hull") and any((k, r) in both for r in rules)]
    if rows:
        out += ["", f"Geometries {head['geoms']}, per class (the same columns)", "", "| class | " + " | ".join(rules) + " |",
                "|---|" + "---|" * len(rules)]
        out += class_rows({((), k, r): v for (k, r), v in both.items()}, fields, rows, rules, ((),))
    if stab:
        out += ["", "`start_boundary` lines by what is just behind and just ahead of the start (exact geometry; `events` = the "
                "boundary crossings at parameter 0 in the rule's order, a diagnosis). Each cell: judged / failing / short of length. "
                "`in` and `out` of the kind name are relative to ONE triangle of the point: at a vertex they do not say what is behind or ahead.",
                "", "| geometries | behind | ahead | events at 0 | " + " | ".join(rules) + " |", "|---|---|---|---|" + "---|" * len(rules)]
        sums = {}
        for key in sorted(stab):
            out.append("| " + " | ".join(key) + " | " + " | ".join(" / ".join(map(str, stab[key].get(r, [0, 0, 0]))) for r in rules) + " |")
            for r, v in stab[key].items():
                y = sums.setdefault(key[:3], {}).setdefault(r, [0, 0, 0])
                for i in range(3):
                    y[i] += v[i]
        for key in sorted(sums):
            out.append("| " + " | ".join(key) + " | all | " + " | ".join(" / ".join(map(str, sums[key].get(r, [0, 0, 0]))) for r in rules) + " |")
    out += ["", "## First failing line per (kind, rule)", ""]
    for key in sorted(firsts):
        out.append(f"- {key}: {firsts[key]}")
    text = "\n".join(out)
    print(text)
    print(f"\nlines sha256 {hl.hexdigest()}\nresults sha256 {hashlib.sha256(text.encode()).hexdigest()}")


if __name__ == "__main__":
    main()
