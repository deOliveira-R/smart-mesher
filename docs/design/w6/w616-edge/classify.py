"""Every line of the dump against an exact reference, every failing line classified by its FIRST wrong decision, and
counterfactual walks. Usage: python3 classify.py DUMP.jsonl [...] ; prints `W616|...` rows.

Definitions (all on the exact line p0 + t d of the floats the tracker was given):
  HOLDS  a tetrahedron holds the line at T when its closed exact parameter interval contains T and goes on past it
         (by more than 1e-12).
  dist   how far the line is from a cell the walk books length in: the largest distance outside that cell of the two
         ends of a booked segment longer than 1e-9. At rounding size (<= 1e-12) the line lies in a face or along an edge
         and more than one cell is right; "far cell" below is dist > 1e-12.
  W      length booked by a walk in a cell outside that cell's exact interval, summed over the line ("wrong cell
         length"; needs no choice between two cells that share the line).
  fate   the tracker's: Lost, SumOff (|sum - hull chord| > 1e-9), Ok. `wrong cell` is W > 1e-9, counted apart.
  first wrong decision: take the first step that books length outside its cell (or the loss when no step does); go back
         over the run of cells that do not hold the line. If the run reaches step 0 it is the START (locate chose the
         cell); else it is the face choice made in the last cell that held the line.
"""
import collections
import math
import sys
from multiprocessing import get_context

from model import Exact, load, walk, edges_of, edge_dist, violation  # first: puts ../w615-flight on the path

import core
import flight
import today

HOLD = 1e-12
WTOL = 1e-9
FAR = 1e-12
M = None
LINES = None
EDGES = None
BOXES = None


def holds(E, c, T):
    iv = E.interval(c)
    return iv is not None and iv[0] <= T + HOLD and iv[1] > T + HOLD


def booked(E, steps):
    """(W, index of the first step that books more than 1e-12 outside its cell or None)."""
    T, W, first = 0.0, 0.0, None
    for k, (c, t) in enumerate(steps):
        if t > 0.0:
            iv = E.interval(c)
            inside = 0.0 if iv is None else max(0.0, float(min(core.Fr(T + t), iv[1]) - max(core.Fr(T), iv[0])))
            out = max(0.0, t - inside)
            if out > HOLD:
                W += out
                if first is None:
                    first = k
        T += t
    return W, first


def exact_start(E, cell0):
    """A cell that holds the line at 0, found by breadth-first search over face neighbours of `cell0`."""
    seen, queue = {cell0}, [cell0]
    while queue and len(seen) < 400:
        c = queue.pop(0)
        if holds(E, c, 0.0):
            return c
        for f in M.cell_faces[c]:
            n = M.other(f, c)
            if n != core.NONE and n not in seen:
                seen.add(n)
                queue.append(n)
    return None


def walk_anchored(cell, p0, d, tol, cap=2000):
    """The line KEPT: every exit is computed from p0 (t is absolute), never from a rounded crossing point. Otherwise
    today's `exit_convex` (same tolerance, same ties, same grazing skip)."""
    c, T, entry, steps = cell, 0.0, core.NONE, []
    for _ in range(cap):
        cand, tmin = [], math.inf
        for f in M.cell_faces[c]:
            fa = M.faces[f]
            s = 1.0 if fa.left == c else -1.0
            md = s * core.dot3(fa.nrm, d)
            slack = s * (fa.d - core.dot3(fa.nrm, p0))
            here = slack - md * T
            if here < -tol:
                return "Lost:Outside", steps
            if md <= 0.0 or (md <= today.GRAZE_COS and (f == entry or here <= tol)):
                continue
            t = max(slack / md, T)
            cand.append((t, f))
            tmin = min(tmin, t)
        if not cand:
            return "Lost:NoExit", steps
        tie = core.tie_width(p0, tmin)
        t_best, f_best = tmin, min(f for t, f in cand if t <= tmin + tie)
        steps.append((c, t_best - T))
        T, entry = t_best, f_best
        c = M.other(f_best, c)
        if c == core.NONE:
            return "Exit", steps
    return "Lost:Cap", steps


def _walk_flight(cell, p0, d, cap=2000):
    """flight2x of ../w615-flight/flight.py (the rule of w615-flight.md section 6) FORCED ON in every cell of the planar
    mesh (`any_nonplanar` and `nonplanar_cell` set true), from the start cell the tracker located."""
    st = today.St(cell, p0, d)
    steps = []
    # `step_flight` falls back to today's step when the mesh has no non-planar face: say it has one, in every cell
    M.any_nonplanar, M.nonplanar_cell = True, [True] * M.nc
    for _ in range(cap):
        c = st.cell
        try:
            t, end = flight.step_flight(M, st, math.inf, 2, True, True)
        except today.Lost as e:
            return "Lost:" + e.why, steps
        steps.append((c, t))
        if end == "boundary":
            return "Exit", steps
    return "Lost:Cap", steps


def far(p0, d, steps):
    """`dist` of the module text."""
    T, worst = 0.0, 0.0
    for c, t in steps:
        if t > 1e-9:
            for x in (T, T + t):
                worst = max(worst, violation(M, c, core.madd3(p0, d, x)))
        T += t
    return worst


def violation_float(c, p):
    worst = -math.inf
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        worst = max(worst, -s * (fa.d - core.dot3(fa.nrm, p)))
    return worst


def locate_by_line(cell0, p0, d, window):
    """PROPOSED start rule, in floats, no new tolerance: the candidates are the cells the point is inside or within `tol`
    of (as today); each candidate's line interval [t_in, t_out] comes from its own planes. window=False: the smallest
    max(t_in, 0), then the largest t_out. window=True: the most of the first `tol` of the line. Ties: lowest cell."""
    tol = today.TOL
    best = None
    for c, (bl, bh) in enumerate(BOXES):
        if any(p0[k] < bl[k] - tol or p0[k] > bh[k] + tol for k in range(3)) or violation_float(c, p0) > tol:
            continue
        lo, hi = -math.inf, math.inf
        for f in M.cell_faces[c]:
            fa = M.faces[f]
            s = 1.0 if fa.left == c else -1.0
            md = s * core.dot3(fa.nrm, d)
            slack = s * (fa.d - core.dot3(fa.nrm, p0))
            if md > 0.0:
                hi = min(hi, slack / md)
            elif md < 0.0:
                lo = max(lo, slack / md)
            elif slack < 0.0:
                lo, hi = math.inf, -math.inf
        a = max(lo, 0.0)
        if hi > a:
            key = (-(min(hi, tol) - a), c) if window else (a, -hi, c)
            if best is None or key < best[0]:
                best = (key, c)
    return cell0 if best is None else best[1]


def _never(*_a):
    raise AssertionError("the flight rule fell back to today's step")


def walk_flight(cell, p0, d):
    """`_walk_flight` with both of `step_flight`'s ways back to today's code closed, so that a silent fallback cannot
    pass for the flight rule."""
    keep = today.step_today, flight.planar_cell_step
    today.step_today, flight.planar_cell_step = _never, _never
    try:
        return _walk_flight(cell, p0, d)
    finally:
        today.step_today, flight.planar_cell_step = keep


def outcome(E, end, steps, length):
    W = far(tuple(float(x) for x in E.p), tuple(float(x) for x in E.d), steps)
    if end.startswith("Lost"):
        return "lost", W
    if abs(sum(t for _c, t in steps) - length) > 1e-9:
        return "sum off", W
    return "ok", W


def choice_kind(p0, d, step, entry):
    """What made the face choice `step` = (cell, t, face, pos) leave a cell that held the line."""
    c, t, face, o = step
    cand = []
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        md = s * core.dot3(fa.nrm, d)
        slack = s * (fa.d - core.dot3(fa.nrm, o))
        if md <= 0.0 or (md <= today.GRAZE_COS and (f == entry or slack <= today.TOL)):
            continue
        cand.append((max(slack / md, 0.0), f, slack))
    tmin = min(x[0] for x in cand)
    tied = [f for tt, f, _s in cand if tt <= tmin + core.tie_width(o, tmin)]
    slack = next(s for _t, f, s in cand if f == face)
    skipped = sum(1 for f in M.cell_faces[c]
                  if 0.0 < (1.0 if M.faces[f].left == c else -1.0) * core.dot3(M.faces[f].nrm, d) <= today.GRAZE_COS)
    if skipped:
        return "grazing skip"
    if len(tied) > 1:
        return "tie (lowest face id)"
    if slack < 0.0:
        return "clamp (point beyond the exit plane, within tol)"
    return "plain minimum"


def judge(i):
    ln = LINES[i]
    p0, d, length = tuple(ln["p0"]), tuple(ln["d"]), ln["len"]
    E = Exact(M, p0, d)
    end, st4 = walk(M, ln["cell"], p0, d)
    steps = [(c, t) for c, t, _f, _o in st4]
    W, first = booked(E, steps)
    dist = far(p0, d, steps)
    r = dict(i=i, kind=ln["kind"], fate=ln["fate"], W=W, dist=dist, wrong=dist > FAR)
    # the proposed start rules are run on EVERY line, failing or not
    for name, window in (("start rule: earliest entry", False), ("start rule: most of the first tol", True)):
        c = locate_by_line(ln["cell"], p0, d, window) if ln["cell"] >= 0 else -1
        e2, s2 = walk(M, c, p0, d)
        r[name] = outcome(E, e2, [(c_, t) for c_, t, _f, _o in s2], length)
    r["start"] = ln["start"]
    if ln["fate"] == "Ok" and dist <= FAR:
        # flight2x also on a sample of the lines that are right today, chosen before any run: every 10th
        if i % 10 == 0:
            r["flight on a right line"] = outcome(E, *walk_flight(ln["cell"], p0, d), length)
        return r
    # first wrong decision
    T_of = [0.0]
    for _c, t in steps:
        T_of.append(T_of[-1] + t)
    # the cells visited, plus the one the walk was about to use when it stopped
    cells = [c for c, _t in steps]
    if end.startswith("Lost"):
        cells.append(M.other(st4[-1][2], st4[-1][0]) if st4 else ln["cell"])
    k = first if first is not None else len(cells) - 1
    j = k
    if holds(E, cells[j], T_of[j]):
        cause = "unclassified (the step that books outside starts in a cell that holds the line)"
        decision = k
    else:
        while j > 0 and not holds(E, cells[j - 1], T_of[j - 1]):
            j -= 1
        decision = j
        if j == 0:
            cause = "start: locate chose a cell that does not hold the line"
        else:
            entry = st4[j - 2][2] if j >= 2 else core.NONE
            cause = "in flight: " + choice_kind(p0, d, st4[j - 1], entry)
    if j == 0:
        # how the wrong start cell passed `convex_probe`: the faces the start point is outside of (slack < 0), all of
        # which the direction "enters" (n.d < 0) by the sign of n.d alone
        mds = []
        for f in M.cell_faces[cells[0]]:
            fa = M.faces[f]
            sg = 1.0 if fa.left == cells[0] else -1.0
            if sg * (fa.d - core.dot3(fa.nrm, p0)) < 0.0:
                mds.append(sg * core.dot3(fa.nrm, d))
        if not mds:
            cause += " [S0 the point is not outside any face of it]"
        elif all(abs(x) <= today.GRAZE_COS for x in mds):
            cause += " [S1 outside only faces the line is parallel to (|n.d| <= 1e-9)]"
        else:
            cause += " [S2 outside a face the line crosses obliquely, too late or never]"
    r["cause"] = cause
    r["step"] = decision
    r["d0"] = edge_dist(M, EDGES, p0)
    c_wrong = cells[decision]
    pos = core.madd3(p0, d, T_of[decision])
    r["viol"] = violation(M, c_wrong, pos)
    r["miss"] = E.interval(c_wrong) is None
    r["flight end"] = walk_flight(ln["cell"], p0, d)[0]
    # counterfactuals
    s = exact_start(E, ln["cell"]) if ln["cell"] >= 0 else None
    for name, cf in (
        ("exact start, today's walk", None if s is None else walk(M, s, p0, d)),
        ("exact start, line kept", None if s is None else walk_anchored(s, p0, d, today.TOL)),
        ("located start, line kept", walk_anchored(ln["cell"], p0, d, today.TOL)),
        ("located start, flight2x forced", walk_flight(ln["cell"], p0, d)),
    ):
        if cf is None:
            r[name] = ("no exact start", 0.0)
            continue
        e2, s2 = cf
        if s2 and len(s2[0]) == 4:
            s2 = [(c, t) for c, t, _f, _o in s2]
        r[name] = outcome(E, e2, s2, length)
    return r


def decade(x):
    return "0" if x == 0 else f"1e{math.floor(math.log10(abs(x)))}"


def boxes(M):
    out = []
    for c in range(M.nc):
        vs = [M.verts[v] for f in M.cell_faces[c] for v in M.faces[f].ring]
        out.append((tuple(min(v[k] for v in vs) for k in range(3)), tuple(max(v[k] for v in vs) for k in range(3))))
    return out


def main(paths):
    global M, LINES, EDGES, BOXES
    for path in paths:
        tag = path.rsplit("/", 1)[-1].removesuffix(".jsonl")
        M, LINES = load(path)
        EDGES = edges_of(M)
        BOXES = boxes(M)
        with get_context("fork").Pool() as pool:
            res = pool.map(judge, range(len(LINES)), chunksize=64)
        n = collections.Counter(r["fate"] for r in res)
        wrong_ok = sum(1 for r in res if r["fate"] == "Ok" and r["wrong"])
        print(f"W616|{tag}|lines {len(res)}|lost {n['Lost']}|sum off {n['SumOff']}|right total but books a far cell {wrong_ok}")
        bins = collections.Counter(("rounding (<=1e-12)" if r["dist"] <= FAR else "within tol" if r["dist"] <= today.TOL * 1.0000001 else "beyond tol", r["fate"]) for r in res)
        print(f"W616|{tag}|dist of the booked cells by fate {dict(sorted(bins.items()))}")
        print(f"W616|{tag}|first definition: right total and wrong cell length W > 1e-9 (exact closed cells)|{sum(1 for r in res if r['fate'] == 'Ok' and r['W'] > WTOL)}")
        right = [r for r in res if "flight on a right line" in r]
        for hull in (False, True):
            sub = [r for r in right if r["start"] != hull]
            o = collections.Counter(r["flight on a right line"][0] for r in sub)
            far_ = sum(1 for r in sub if r["flight on a right line"][0] == "ok" and r["flight on a right line"][1] > FAR)
            print(f"W616|{tag}|flight2x on right lines (every 10th)|{'hull start' if hull else 'start on a point'}|lines {len(sub)}|{dict(sorted(o.items()))}|of the ok, far cell {far_}")
        for fate_ in ("Lost", "SumOff"):
            sub = [r for r in res if r["fate"] == fate_]
            for hull in (False, True):
                part = [r for r in sub if r["start"] != hull]
                o = collections.Counter(r["located start, flight2x forced"][0] for r in part)
                far_ = sum(1 for r in part if r["located start, flight2x forced"][0] == "ok" and r["located start, flight2x forced"][1] > FAR)
                print(f"W616|{tag}|flight2x on failing lines|{fate_}|{'hull start' if hull else 'start on a point'}|lines {len(part)}|{dict(sorted(o.items()))}|of the ok, far cell {far_}")
        ends = collections.Counter(r["flight end"] for r in res if r["fate"] != "Ok")
        print(f"W616|{tag}|flight2x on failing lines|how the walk ended {dict(sorted(ends.items()))}")
        seen_kinds = set()
        for r in res:
            key = (r["kind"], r["fate"])
            if r["fate"] != "Ok" and key not in seen_kinds and tag.startswith("kuhn"):
                seen_kinds.add(key)
                ln = LINES[r["i"]]
                print(f"W616|{tag}|first failing|{r['kind']}|{r['fate']}|line {r['i']}|p0 {ln['p0']}|d {ln['d']}|sum - length {ln['err']}")
        for name in ("start rule: earliest entry", "start rule: most of the first tol"):
            o = collections.Counter(r[name][0] for r in res)
            f = sum(1 for r in res if r[name][0] == "ok" and r[name][1] > FAR)
            worse = sum(1 for r in res if r["fate"] == "Ok" and r[name][0] != "ok")
            mx = max(r[name][1] for r in res if r[name][0] == "ok")
            print(f"W616|{tag}|{name}|all lines {dict(sorted(o.items()))}|of the ok, far cell {f} (max dist {mx:.3e})|lines ok today and not ok under the rule {worse}")
        for group, sel in (("lost", lambda r: r["fate"] == "Lost"), ("sum off", lambda r: r["fate"] == "SumOff"),
                           ("right total, far cell", lambda r: r["fate"] == "Ok" and r["wrong"])):
            rows = [r for r in res if sel(r)]
            if not rows:
                continue
            causes = collections.Counter(r["cause"] for r in rows)
            for c, k in sorted(causes.items()):
                sub = [r for r in rows if r["cause"] == c]
                d0 = collections.Counter(decade(r["d0"]) for r in sub)
                vi = collections.Counter(decade(r["viol"]) for r in sub)
                miss = sum(1 for r in sub if r["miss"])
                first = sub[0]
                print(f"W616|{tag}|{group}|cause {c}|{k}|line misses the chosen cell altogether {miss}|start point to nearest edge {dict(sorted(d0.items()))}|point outside the chosen cell {dict(sorted(vi.items()))}|dist max {max(r['dist'] for r in sub):.3e}|first line {first['i']} ({first['kind']}) step {first['step']}")
            print(f"W616|{tag}|{group}|by kind {dict(sorted(collections.Counter(r['kind'] for r in rows).items()))}")
            for name in ("exact start, today's walk", "exact start, line kept", "located start, line kept", "located start, flight2x forced"):
                for c in sorted(causes):
                    sub = [r for r in rows if r["cause"] == c]
                    o = collections.Counter(r[name][0] for r in sub)
                    w = sum(1 for r in sub if r[name][0] == "ok" and r[name][1] > FAR)
                    print(f"W616|{tag}|{group}|counterfactual {name}|cause {c}|{dict(sorted(o.items()))}|of the ok, far cell: {w}")


if __name__ == "__main__":
    main(sys.argv[1:])
