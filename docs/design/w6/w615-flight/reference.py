"""W6-15 PROTOA: the reference, INDEPENDENT of every rule under test.

It uses no edge signs of a line pair, no perturbation, no clusters, no tolerance, no tracker code. Only exact
rational arithmetic on the fan triangles (the surface the cells are defined by):
  * `locate_exact(p)`: the cell containing the exact point p = the cell on the near side of the FIRST fan triangle hit
    by an exact ray cast from p (a direction hitting an edge or vertex of the fan is discarded and the next one tried).
  * `reference(P0, P1)`: for the exact line through the two floats, every exact intersection with every closed fan
    triangle gives a critical parameter; between consecutive critical parameters the line meets no surface, so the cell
    is `locate_exact` at the midpoint; the chord of a cell is the exact length of its intervals.
"""
from core import *

_DEG = object()
AXES = [(0, 0, 1), (0, 0, -1), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0)]
GENERIC = [(1, 2, 3), (-3, 1, 2), (2, -5, 1), (7, 3, -4), (-1, -9, 5), (13, -7, 11), (-17, 19, 23)]


def _cast(M, p, pf, c):
    best = None
    axis = None
    for k in range(3):
        if c[k] != 0 and c[(k + 1) % 3] == 0 and c[(k + 2) % 3] == 0:
            axis = k
    for fi, j, t in M.all_tris:
        if axis is not None:
            a1, a2 = (axis + 1) % 3, (axis + 2) % 3
            bb = t.bb
            if pf[a1] < bb[a1][0] or pf[a1] > bb[a1][1] or pf[a2] < bb[a2][0] or pf[a2] > bb[a2][1]:
                continue
        nd = t.n[0] * c[0] + t.n[1] * c[1] + t.n[2] * c[2]
        num = t.n[0] * (t.A[0] - p[0]) + t.n[1] * (t.A[1] - p[1]) + t.n[2] * (t.A[2] - p[2])
        if nd == 0:
            if num == 0:
                return _DEG
            continue
        s = num / nd
        if s < 0:
            continue
        h = (p[0] + s * c[0], p[1] + s * c[1], p[2] + s * c[2])
        sg = []
        for (P, Q) in ((t.A, t.B), (t.B, t.C), (t.C, t.A)):
            e = sub3(Q, P)
            w = sub3(h, P)
            v = dot3(cross3(e, w), t.n)
            sg.append(v)
        if min(sg) < 0:
            continue
        if min(sg) == 0:
            return _DEG
        if s == 0:
            return _DEG
        if best is None or s < best[0]:
            best = (s, fi, nd > 0)
    return best


def locate_exact(M, p):
    """Cell (or NONE) containing the exact point p (3 rationals)."""
    pf = tuple(float(x) for x in p)
    for c in AXES + GENERIC:
        c = tuple(Fr(x) for x in c)
        r = _cast(M, p, pf, c)
        if r is _DEG:
            continue
        if r is None:
            return NONE
        s, fi, along = r
        f = M.faces[fi]
        return f.left if along else f.right
    raise ArithmeticError("locate_exact: every cast direction degenerate")


class Ref:
    pass


def reference(M, P0, P1):
    """The exact line through the floats P0, P1, from P0 (s = 0) forward. Returns Ref with
    seq = [(cell, length)] merged over equal consecutive cells (cell NONE dropped), full = same without any threshold,
    crit = sorted critical parameters > 0, onsurface = the line runs inside a fan triangle over a stretch."""
    o = frs(P0)
    d = (Fr(P1[0]) - o[0], Fr(P1[1]) - o[1], Fr(P1[2]) - o[2])
    dn = math.sqrt(float(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]))
    if surface_stretches(M, o, d):  # the line runs INSIDE a fan triangle: no cell is defined there, so no sequence
        r = Ref()
        r.onsurface, r.insurface, r.ambig, r.last_outside = True, True, False, True
        r.seq, r.full, r.crit, r.evs, r.dn, r.gap, r.total, r.sinmin, r.ntri = [], [], [], [], dn, 0.0, 0.0, 1.0, 0
        return r
    crit = set()
    onsurf = False
    ntri = 0
    sinmin = 1.0
    evs = []
    for fi, j, t in M.all_tris:
        nd = t.n[0] * d[0] + t.n[1] * d[1] + t.n[2] * d[2]
        num = t.n[0] * (t.A[0] - o[0]) + t.n[1] * (t.A[1] - o[1]) + t.n[2] * (t.A[2] - o[2])
        if nd == 0:
            if num == 0:
                onsurf = True  # the line lies in the plane of this triangle (inside it or not): checked coarsely below
            continue
        s = num / nd
        if s < Fr(-1, 10 ** 6):
            continue
        h = (o[0] + s * d[0], o[1] + s * d[1], o[2] + s * d[2])
        ok = True
        for (P, Q) in ((t.A, t.B), (t.B, t.C), (t.C, t.A)):
            if dot3(cross3(sub3(Q, P), sub3(h, P)), t.n) < 0:
                ok = False
                break
        if ok:
            ntri += 1
            evs.append(float(s) * dn)
            if s > 0:
                crit.add(s)
                nn = math.sqrt(float(dot3(t.n, t.n)))
                sinmin = min(sinmin, abs(float(nd)) / (nn * math.sqrt(float(dot3(d, d)))))
    cs = sorted(crit)
    pts = [Fr(0)] + cs
    cells = []
    for a, b in zip(pts, pts[1:]):
        m = (a + b) / 2
        cells.append((locate_exact(M, (o[0] + m * d[0], o[1] + m * d[1], o[2] + m * d[2])), float((b - a)) * dn, b - a))
    # the part after the last critical parameter is outside (checked)
    if cs:
        m = cs[-1] + 1
    else:
        m = Fr(1)  # not o itself: o may lie on the surface, where every cast is degenerate
    last = locate_exact(M, (o[0] + m * d[0], o[1] + m * d[1], o[2] + m * d[2]))
    r = Ref()
    r.crit = cs
    r.last_outside = last == NONE
    r.onsurface = onsurf
    r.ntri = ntri
    r.evs = sorted(evs)
    r.sinmin = max(sinmin, 1e-300)
    r.dn = dn
    r.insurface = False
    r.gap = gap_of([(c, l) for c, l, _ in cells])
    full = []
    entered = False
    for c, l, _ in cells:
        if c == NONE:
            if entered:
                break  # a vacuum ray ends at its first exit (a no-op on a convex hull, geometries (a) to (d))
            continue
        entered = True
        if full and full[-1][0] == c:
            full[-1][1] += l
        else:
            full.append([c, l])
    r.full = [tuple(x) for x in full]
    r.seq = merge_thresh([(c, l) for c, l in r.full], 1e-9)
    r.ambig = any(0.5e-9 <= l <= 2e-9 for c, l in r.full)
    r.total = sum(l for c, l in r.full)
    return r


def surface_stretches(M, o, d):
    """[(s0, s1, triangle)]: the stretches of positive length, reaching s > 0, on which the exact line o + s d runs inside
    a closed fan triangle."""
    out = []
    for fi, j, t in M.all_tris:
        if t.n[0] * d[0] + t.n[1] * d[1] + t.n[2] * d[2] != 0 or dot3(t.n, sub3(t.A, o)) != 0:
            continue
        lo, hi = None, None
        ok = True
        for (P, Q) in ((t.A, t.B), (t.B, t.C), (t.C, t.A)):
            e = sub3(Q, P)
            f0 = dot3(cross3(e, sub3(o, P)), t.n)
            f1 = dot3(cross3(e, d), t.n)
            if f1 == 0:
                if f0 < 0:
                    ok = False
                    break
            elif f1 > 0:
                lo = -f0 / f1 if lo is None else max(lo, -f0 / f1)
            else:
                hi = -f0 / f1 if hi is None else min(hi, -f0 / f1)
        if ok and lo is not None and hi is not None and hi > lo and hi > 0:
            out.append((lo, hi, t))
    return out


def gap_of(steps):
    """Length travelled before the first chord above 1e-9 (cell NONE and slivers before it)."""
    g = 0.0
    for c, l in steps:
        if c != NONE and l > 1e-9:
            break
        g += l
    return g


def merge_thresh(steps, thr):
    """Merge equal consecutive cells (lengths add: a Limit splits a chord), drop chords <= thr, merge again."""
    def merge(st):
        out = []
        for c, l in st:
            if out and out[-1][0] == c:
                out[-1] = (c, out[-1][1] + l)
            else:
                out.append((c, l))
        return out
    return merge([(c, l) for c, l in merge(steps) if l > thr])


def selfcheck(M):
    """Every face: a point 1e-4 off the centroid of its ring, along the mean normal, is in `left` on the negative side and
    in `right` on the positive side (a wrong orientation or a non-conforming mesh fails here)."""
    for f in M.faces:
        s = (0.0, 0.0, 0.0)
        for v in f.ring:
            s = add3(s, M.verts[v])
        c = mul3(s, 1.0 / len(f.ring))
        for sg, cell in ((-1, f.left), (1, f.right)):
            got = locate_exact(M, frs(madd3(c, f.nrm, sg * 1e-4)))
            if got != cell:
                raise AssertionError(f"mesh {M.name}: face {f.ix} side {sg}: expected cell {cell}, exact locate gives {got}")
