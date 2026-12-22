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
from fractions import Fraction as Fr
from multiprocessing import get_context

from model import Exact, load, walk, edge_dist, violation, planes  # first: puts ../w615-flight on the path

import core
import flight
import today

HOLD = 1e-12
WTOL = 1e-9
FAR = 1e-12
# For a line that FAILS (lost, or sum off by more than SUM_TOL) the second class test never asks for more than a tenth of
# the sum bound. Changed after the third review: FAR times the coordinate magnitude is 1e-8 at 1e4, above the bound.
SUM_TOL = 1e-9
TAG = ""
FULL_FLIGHT = False  # flight2x on every right line of this dump, not only every 10th
M = None
LINES = None
EDGES = None
BOXES = None
GRID = None

SKIP = "in flight: the true exit face is skipped as grazing (0 < n.d <= 1e-9)"
# added after the second review's results (the first test missed lines whose exact line had already left the cell)
SKIP2 = "in flight: the step taken ends outside a face that was skipped as grazing"


def grid_of(boxes_):
    """Cells bucketed by their boxes (only to find the candidates near a point; the tests on them are unchanged)."""
    lo = tuple(min(b[0][k] for b in boxes_) for k in range(3))
    hi = tuple(max(b[1][k] for b in boxes_) for k in range(3))
    n = max(1, round((len(boxes_) / 6) ** (1 / 3)))
    h = tuple((hi[k] - lo[k]) / n for k in range(3))
    B = collections.defaultdict(list)
    for c, (bl, bh) in enumerate(boxes_):
        r = [range(cell_ix(bl[k] - 1e-5, lo[k], h[k], n), cell_ix(bh[k] + 1e-5, lo[k], h[k], n) + 1) for k in range(3)]
        for i in r[0]:
            for j in r[1]:
                for m in r[2]:
                    B[(i, j, m)].append(c)
    return lo, h, n, B


def cell_ix(x, lo, h, n):
    return min(n - 1, max(0, math.floor((x - lo) / h)))


def near_cells(p, reach=0):
    lo, h, n, B = GRID
    at = [cell_ix(p[k], lo[k], h[k], n) for k in range(3)]
    out = set()
    for i in range(at[0] - reach, at[0] + reach + 1):
        for j in range(at[1] - reach, at[1] + reach + 1):
            for m in range(at[2] - reach, at[2] + reach + 1):
                out.update(B.get((i, j, m), ()))
    return sorted(out)


def near_edge_dist(p):
    e = set()
    for c in near_cells(p, 1):
        for f in M.cell_faces[c]:
            r = M.faces[f].ring
            for i in range(len(r)):
                a, b = r[i], r[(i + 1) % len(r)]
                e.add((min(a, b), max(a, b)))
    return edge_dist(M, sorted(e), p)


def exact_exit(E, c):
    """The faces through which the exact line leaves tetrahedron c (the planes that give t_out)."""
    iv = E.interval(c)
    if iv is None:
        return []
    out = []
    for n, off, f in planes(M, c):
        nd = core.dot3(n, E.d)
        if nd > 0 and (off - core.dot3(n, E.p)) / nd == iv[1]:
            out.append(f)
    return out


def skipped_true_exit(E, p0, d, c, o, entry, T_next):
    """The condition of `walk.rs` `exit_convex` at this step (its own position and entry face), and the exact line: a face
    through which the line really leaves c is skipped, and the walk's next parameter lies beyond that exit. Returns
    "" or which half of the condition skipped it."""
    iv = E.interval(c)
    if iv is None or not core.Fr(T_next) > iv[1] + core.Fr(HOLD):
        return ""
    for f in exact_exit(E, c):
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        md = s * core.dot3(fa.nrm, d)
        slack = s * (fa.d - core.dot3(fa.nrm, o))
        if 0.0 < md <= today.GRAZE_COS:
            if slack <= today.TOL:
                return "slack <= tol"
            if f == entry:
                return "entry face"
    return ""


def walk_variant(variant, cell, p0, d, cap=2000):
    """Today's walk with the grazing skip of `exit_convex` changed (replica only). `entry only`: a grazing face is skipped
    only when it is the entry face. `slack <= 0`: skipped when it is the entry face or the point is on or beyond it."""
    keep = today.exit_convex
    today.exit_convex = VARIANTS[variant]
    try:
        return walk(M, cell, p0, d, cap)
    finally:
        today.exit_convex = keep


def variant_exit(limit):
    def exit_(M_, c, o, d, entry):
        cand, tmin = [], math.inf
        for f in M_.cell_faces[c]:
            fa = M_.faces[f]
            s = 1.0 if fa.left == c else -1.0
            md = s * core.dot3(fa.nrm, d)
            slack = s * (fa.d - core.dot3(fa.nrm, o))
            if slack < -today.TOL:
                raise today.Lost("Outside")
            if md <= 0.0 or (md <= today.GRAZE_COS and (f == entry or (limit is not None and slack <= limit))):
                continue
            t = max(slack / md, 0.0)
            cand.append((t, f))
            tmin = min(tmin, t)
        if not cand:
            raise today.Lost("NoExit")
        tie = core.tie_width(o, tmin)
        return tmin, min(f for t, f in cand if t <= tmin + tie)

    return exit_


VARIANTS = {"walk: skip a grazing face only if it is the entry face": variant_exit(None),
            "walk: skip a grazing face if entry, or slack <= 0": variant_exit(0.0)}


KEPT = {"line kept, today's skip": "tol", "line kept, skip only if entry or slack <= 0": 0.0,
        "line kept, skip only the entry face": None}


def skipped_before_step_end(E, d, c, o, entry, T_next, by_distance=True, limit=None):
    """The exact criterion added after the second review. The walk's own condition skips a face of c (`slack <= tol`, at
    its own position) whose plane the exact line crosses outward, and the step taken ends beyond it: by more than FAR in
    distance (`by_distance`, the class test; `limit`
    replaces FAR when given), or by more than HOLD in the line parameter (the first form, printed only to
    show that it is also met by lines that are right). The crossing of the plane exists whether or not the line is still
    inside the tetrahedron."""
    for n, off, f in planes(M, c):
        nd = core.dot3(n, E.d)
        if nd <= 0:
            continue
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        md = s * core.dot3(fa.nrm, d)
        slack = s * (fa.d - core.dot3(fa.nrm, o))
        if 0.0 < md <= today.GRAZE_COS and slack <= today.TOL:
            past = core.Fr(T_next) - (off - core.dot3(n, E.p)) / nd
            if past > 0 and (float(past * nd) / core.norm3(tuple(float(k) for k in n)) > (FAR if limit is None else limit) if by_distance else past > core.Fr(HOLD)):
                return True
    return False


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


def walk_anchored(cell, p0, d, tol, cap=2000, limit="tol"):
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
            skip = tol if limit == "tol" else limit
            if md <= 0.0 or (md <= today.GRAZE_COS and (f == entry or (skip is not None and here <= skip))):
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
        if t > 1e-9 * M.scale:
            for x in (T, T + t):
                worst = max(worst, violation(M, c, core.madd3(p0, d, x)))
        T += t
    return worst


def face_slacks(c, p):
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        yield fa.d - core.dot3(fa.nrm, p)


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
    for c in near_cells(p0):
        bl, bh = BOXES[c]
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


def set_box():
    """The exact corners of the mesh's box (the jitter leaves the boundary vertices on it)."""
    global LO, HI
    LO = tuple(Fr(min(v[k] for v in M.verts)) for k in range(3))
    HI = tuple(Fr(max(v[k] for v in M.verts)) for k in range(3))


def box_exit(p, v):
    """Smallest parameter at which p + s v (rationals) leaves the box of the mesh's vertices."""
    return min(((HI[k] if v[k] > 0 else LO[k]) - p[k]) / v[k] for k in range(3) if v[k] != 0)


def chords(p0, d, length, end, steps):
    """The flight walk's sum against two references: the chord of the TRUE line (`length`, the hull clip of p0 + t d) and
    the exact chord of the line through the two floats p0 and fl(p0 + d), which is the line the flight rule keeps. The
    second is a diagnostic; the criterion stays the first. Returns None for a loss, else (first error, second error,
    |length - the true chord in rationals|)."""
    if end.startswith("Lost"):
        return None
    a = sum(t for _c, t in steps)
    p = core.frs(p0)
    v = core.sub3(core.frs(core.add3(p0, d)), p)
    kept = float(box_exit(p, v)) * core.norm3(tuple(float(x) for x in v))
    u = core.frs(d)
    true = float(box_exit(p, u)) * core.norm3(d)
    return abs(a - length), abs(a - kept), abs(length - true)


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
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        if 0.0 < s * core.dot3(fa.nrm, d) <= today.GRAZE_COS and (f == entry or s * (fa.d - core.dot3(fa.nrm, o)) <= today.TOL):
            return "a grazing face skipped that is not the exact exit"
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
    # and so are the variants of the grazing skip, alone and after the start rule
    for name in VARIANTS:
        for label, c in ((name, ln["cell"]), (name + " + start rule", None)):
            if c is None:
                c = locate_by_line(ln["cell"], p0, d, False) if ln["cell"] >= 0 else -1
            e2, s2 = walk_variant(name, c, p0, d)
            r[label] = outcome(E, e2, [(c_, t) for c_, t, _f, _o in s2], length)
    for name, limit in KEPT.items():
        e2, s2 = walk_anchored(ln["cell"], p0, d, today.TOL, limit=limit)
        r[name] = outcome(E, e2, s2, length)
    r["start"] = ln["start"]
    # the extended criterion on EVERY line, so that the number of right lines that meet it is known
    for key, by_distance, limit in (("skip2", True, None), ("skip2 failing", True, min(FAR, SUM_TOL / 10)), ("skip2 by parameter", False, None)):
        r[key] = False
        T_all = 0.0
        for k_, (c_, t_, _f, o_) in enumerate(st4):
            T_all += t_
            if skipped_before_step_end(E, d, c_, o_, st4[k_ - 1][2] if k_ else core.NONE, T_all, by_distance, limit):
                r[key] = True
                break
    # W is a length: relative to the box size (changed after the third review; the absolute bound left no right line
    # in this sample from scale 100 up)
    if ln["fate"] == "Ok" and dist <= FAR and W <= WTOL * M.scale:
        # flight2x also on the lines that are right today: all of them on the dumps marked FULL_FLIGHT, else every 10th
        if FULL_FLIGHT or i % 10 == 0:
            end2, s2 = walk_flight(ln["cell"], p0, d)
            r["flight on a right line"] = outcome(E, end2, s2, length)
            r["chords"] = chords(p0, d, length, end2, s2)
        # a line with W above the ABSOLUTE bound is still classified below, under the first definition
        if W <= WTOL:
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

    def skip_at(i):
        if i >= len(st4):
            return ""
        c, _t, _f, o = st4[i]
        return skipped_true_exit(E, p0, d, c, o, st4[i - 1][2] if i >= 1 else core.NONE, T_of[i + 1])

    half = ""
    if not holds(E, cells[j], T_of[j]):
        while j > 0 and not holds(E, cells[j - 1], T_of[j - 1]):
            j -= 1
    decision = j
    if j == 0 and not holds(E, cells[0], 0.0):
        cause = "start: locate chose a cell that does not hold the line"
    else:
        j = None
        # a skip of the true exit at ANY step is looked for first: an earlier step may overshoot its exact interval by
        # rounding alone and would hide it
        skips = [(i, h) for i in range(len(st4)) if holds(E, cells[i], T_of[i]) for h in [skip_at(i)] if h]
        if skips:
            cause, (decision, half) = SKIP, skips[0]
        elif holds(E, cells[decision], T_of[decision]):
            if dist <= FAR and decision < len(st4) and st4[decision][2] in exact_exit(E, cells[decision]):
                cause = "in flight: the true exit face, its parameter off by rounding (dist <= 1e-12)"
            else:
                cause = "unclassified (the step that books outside starts in a cell that holds the line)"
        else:
            entry = st4[decision - 2][2] if decision >= 2 else core.NONE
            cause = "in flight: " + choice_kind(p0, d, st4[decision - 1], entry)
    r["cause_first"] = cause if j != 0 else None
    # only for lines that fail (second definition); the rounding-size lines of the first definition keep their class.
    # Every step is looked at, as for the first test.
    if j != 0 and cause != SKIP and (ln["fate"] != "Ok" or dist > FAR):
        for i in range(len(st4)):
            limit = min(FAR, SUM_TOL / 10) if ln["fate"] != "Ok" else FAR
            if skipped_before_step_end(E, d, st4[i][0], st4[i][3], st4[i - 1][2] if i else core.NONE, T_of[i + 1], limit=limit):
                cause, decision = SKIP2, i
                break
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
    r["cause_first"] = r["cause_first"] or cause
    r["step"] = decision
    r["half"] = half
    r["clear"] = ln["cell"] >= 0 and min(abs(x) for x in face_slacks(ln["cell"], p0)) > 1e-5
    r["d0"] = near_edge_dist(p0)
    c_wrong = cells[decision]
    pos = core.madd3(p0, d, T_of[decision])
    r["viol"] = violation(M, c_wrong, pos)
    r["miss"] = E.interval(c_wrong) is None
    end2, s2 = walk_flight(ln["cell"], p0, d)
    r["flight end"] = end2
    r["chords"] = chords(p0, d, length, end2, s2)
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


def tally(rows, name):
    """What the rule `name` leaves on `rows`, and what it breaks of what has a right total today."""
    o = collections.Counter(r[name][0] for r in rows)
    far_ = sum(1 for r in rows if r[name][0] == "ok" and r[name][1] > FAR)
    worse = [r for r in rows if r["fate"] == "Ok" and r[name][0] != "ok"]
    new_far = sum(1 for r in rows if r["fate"] == "Ok" and not r["wrong"] and r[name][0] == "ok" and r[name][1] > FAR)
    return (f"lost {o['lost']}|sum off {o['sum off']}|far {far_}|right total today, wrong under it {len(worse)}"
            f" (lost {sum(1 for r in worse if r[name][0] == 'lost')})|fully right today, far under it {new_far}")


def decade(x):
    return "0" if x == 0 else f"1e{math.floor(math.log10(abs(x)))}"


def boxes(M):
    out = []
    for c in range(M.nc):
        vs = [M.verts[v] for f in M.cell_faces[c] for v in M.faces[f].ring]
        out.append((tuple(min(v[k] for v in vs) for k in range(3)), tuple(max(v[k] for v in vs) for k in range(3))))
    return out


def main(paths):
    global M, LINES, BOXES, GRID, HOLD, FAR, TAG, FULL_FLIGHT
    for path in paths:
        tag = path.rsplit("/", 1)[-1].removesuffix(".jsonl")
        M, LINES = load(path)
        # lengths: relative to the coordinate scale (at 1e4 an absolute 1e-12 is below one ulp). Changed after the
        # second review's results; scale 1 is as before.
        # A shifted mesh (third review): relative to the coordinate magnitude, which is the scale when not shifted.
        HOLD = FAR = 1e-12 * M.mag
        TAG = tag
        FULL_FLIGHT = tag.startswith("iso") or tag.endswith(("s1000", "s10000"))
        set_box()
        BOXES = boxes(M)
        GRID = grid_of(BOXES)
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
            print(f"W616|{tag}|flight2x on right lines ({'all' if FULL_FLIGHT else 'every 10th'})|{'hull start' if hull else 'start on a point'}|lines {len(sub)}|{dict(sorted(o.items()))}|of the ok, far cell {far_}")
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
        # "right": every line with a right total and no far cell on the FULL_FLIGHT dumps (those with a large W reach the
        # end of `judge` and have their chords too); elsewhere the every-10th sample
        for group, sel in (("right", lambda r: r["fate"] == "Ok" and not r["wrong"] and (FULL_FLIGHT or "flight on a right line" in r)),
                           ("far cell", lambda r: r["fate"] == "Ok" and r["wrong"]),
                           ("sum off", lambda r: r["fate"] == "SumOff"), ("lost", lambda r: r["fate"] == "Lost")):
            rows = [r for r in res if "chords" in r and sel(r)]
            if not rows:
                continue
            c = [r["chords"] for r in rows if r["chords"] is not None]
            print(f"W616|{tag}|flight2x chords|today {group}|lines {len(rows)}|lost {len(rows) - len(c)}|off against the true line {sum(x[0] > SUM_TOL for x in c)} (max {max((x[0] for x in c), default=0.0):.3e})|off against the line through o, fl(o+d) {sum(x[1] > SUM_TOL for x in c)} (max {max((x[1] for x in c), default=0.0):.3e})|right under both {sum(x[0] <= SUM_TOL and x[1] <= SUM_TOL for x in c)}|hull clip minus the rational chord, max {max((x[2] for x in c), default=0.0):.3e}")
        right_ = [r for r in res if r["fate"] == "Ok" and not r["wrong"]]
        print(f"W616|{tag}|extended criterion met by lines right today (right total, no far cell)|by distance {sum(r['skip2'] for r in right_)}|by the distance asked of a failing line {sum(r['skip2 failing'] for r in right_)}|by parameter {sum(r['skip2 by parameter'] for r in right_)}|of {len(right_)}")
        names = ["start rule: earliest entry", "start rule: most of the first tol"] + [v + x for v in VARIANTS for x in ("", " + start rule")] + list(KEPT)
        if tag.startswith(("aim", "iso")):
            for kind in dict.fromkeys(r["kind"] for r in res):
                sub = [r for r in res if r["kind"] == kind]
                print(f"W616|{tag}|row|{kind}|today|lost {sum(r['fate'] == 'Lost' for r in sub)}|sum off {sum(r['fate'] == 'SumOff' for r in sub)}|far {sum(r['fate'] == 'Ok' and r['wrong'] for r in sub)}")
                for name in list(VARIANTS) + list(KEPT):
                    print(f"W616|{tag}|row|{kind}|{name}|{tally(sub, name)}")
            for name in list(VARIANTS) + list(KEPT):
                print(f"W616|{tag}|all rows|{name}|{tally(res, name)}")
        for name in names:
            o = collections.Counter(r[name][0] for r in res)
            f = sum(1 for r in res if r[name][0] == "ok" and r[name][1] > FAR)
            worse = sum(1 for r in res if r["fate"] == "Ok" and r[name][0] != "ok")
            mx = max((r[name][1] for r in res if r[name][0] == "ok"), default=0.0)
            # added after the fourth review: how many of those had no far cell either
            clean = sum(1 for r in res if r["fate"] == "Ok" and not r["wrong"] and r[name][0] != "ok")
            print(f"W616|{tag}|{name}|all lines {dict(sorted(o.items()))}|of the ok, far cell {f} (max dist {mx:.3e})|lines ok today and not ok under the rule {worse}|of them with no far cell today {clean}")
        for group, sel in (("lost", lambda r: r["fate"] == "Lost"), ("sum off", lambda r: r["fate"] == "SumOff"),
                           ("right total, far cell", lambda r: r["fate"] == "Ok" and r["wrong"]),
                           ("first definition (right total, W > 1e-9)", lambda r: r["fate"] == "Ok" and r["W"] > WTOL)):
            rows = [r for r in res if sel(r)]
            if not rows:
                continue
            print(f"W616|{tag}|{group}|causes under the first class test {dict(sorted(collections.Counter(r['cause_first'] for r in rows).items()))}")
            causes = collections.Counter(r["cause"] for r in rows)
            for c, k in sorted(causes.items()):
                sub = [r for r in rows if r["cause"] == c]
                d0 = collections.Counter(decade(r["d0"]) for r in sub)
                vi = collections.Counter(decade(r["viol"]) for r in sub)
                miss = sum(1 for r in sub if r["miss"])
                first = sub[0]
                if c == SKIP:
                    split = collections.Counter((r["half"], "step 0" if r["step"] == 0 else "later step", "start clear (> 1e-5)" if r["clear"] else "start near a face", "dist <= 1e-12" if r["dist"] <= FAR else "far") for r in sub)
                    print(f"W616|{tag}|{group}|cause {c}|split {dict(sorted(split.items()))}")
                print(f"W616|{tag}|{group}|cause {c}|{k}|line misses the chosen cell altogether {miss}|start point to nearest edge {dict(sorted(d0.items()))}|point outside the chosen cell {dict(sorted(vi.items()))}|dist max {max(r['dist'] for r in sub):.3e}|first line {first['i']} ({first['kind']}) step {first['step']}")
            print(f"W616|{tag}|{group}|by kind {dict(sorted(collections.Counter(r['kind'] for r in rows).items()))}")
            for name in ["exact start, today's walk", "exact start, line kept", "located start, line kept", "located start, flight2x forced", "start rule: earliest entry"] + list(VARIANTS) + list(KEPT)[1:]:
                for c in sorted(causes):
                    sub = [r for r in rows if r["cause"] == c]
                    o = collections.Counter(r[name][0] for r in sub)
                    w = sum(1 for r in sub if r[name][0] == "ok" and r[name][1] > FAR)
                    print(f"W616|{tag}|{group}|counterfactual {name}|cause {c}|{dict(sorted(o.items()))}|of the ok, far cell: {w} (max dist {max((r[name][1] for r in sub if r[name][0] == 'ok'), default=0.0):.3e})")


if __name__ == "__main__":
    main(sys.argv[1:])
