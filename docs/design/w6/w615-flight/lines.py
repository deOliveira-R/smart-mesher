"""W6-15 PROTOA: seeded generators of the test lines (all from random.Random seeded by (seed, case, kind, index))."""
import zlib
from core import *
from reference import locate_exact, surface_stretches, reference

KINDS = ["apex", "spoke", "triplane", "parallel", "touch", "edge", "start_apex", "start_spoke", "start_edge", "limit", "scatter"]


def rng_for(seed, case, kind, i):
    return random.Random(zlib.crc32(f"{seed}/{case}/{kind}/{i}".encode()))


# The generators of W6-15 called libm (sin, cos, log10, **, gauss), whose last bit differs between machines. They are
# free of it now (+ - * / and sqrt only: IEEE, the same bits everywhere). LIBM = True (run.py --libm) runs the old ones,
# line for line as before, for comparison.
LIBM = False
DEC16 = (1e-16, 1e-15, 1e-14, 1e-13, 1e-12, 1e-11, 1e-10, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 1e-1, 1.0)
TAN1 = 1.5574077246549023  # tan(1 rad)


def log_uniform(r, lo, hi):
    """A value in [10^lo, 10^hi] (integers lo, hi), log-like: a decade from the table times a uniform mantissa."""
    if LIBM:
        return 10 ** r.uniform(lo, hi)
    return DEC16[r.randrange(lo, hi) + 16] * r.uniform(1, 10)


def log_between(r, lo, hi):
    """A value in [lo, hi] (floats within the table), log-like."""
    if LIBM:
        return 10 ** r.uniform(math.log10(lo), math.log10(hi))
    while True:
        v = r.choice(DEC16) * r.uniform(1, 10)
        if lo <= v <= hi:
            return v


def circle(r):
    """(cos, sin) of a random angle."""
    if LIBM:
        ph = r.uniform(0, 2 * math.pi)
        return math.cos(ph), math.sin(ph)
    while True:
        a, b = r.uniform(-1, 1), r.uniform(-1, 1)
        q = a * a + b * b
        if 0.01 < q <= 1:
            q = math.sqrt(q)
            return a / q, b / q


def arc1(r):
    """(cos, sin) of a random angle in [0, 1] rad."""
    if LIBM:
        ang = r.uniform(0, 1.0)
        return math.cos(ang), math.sin(ang)
    while True:
        c, s = circle(r)
        if c > 0 and 0 <= s <= TAN1 * c:
            return c, s


def frame(face):
    n = face.nrm
    a = (1.0, 0.0, 0.0) if abs(n[0]) < 0.9 else (0.0, 1.0, 0.0)
    e1 = unit3(cross3(n, a))
    e2 = cross3(n, e1)
    return n, e1, e2


def tilt_of(r):
    return r.choice((-1, 1)) * log_uniform(r, -9, -1)


def rand_unit(r):
    if not LIBM:
        return _ball(r)
    while True:
        v = (r.gauss(0, 1), r.gauss(0, 1), r.gauss(0, 1))
        if norm3(v) > 1e-3:
            return unit3(v)


def perp_unit(r, d):
    m = rand_unit(r)
    m = sub3(m, mul3(d, dot3(m, d)))
    return unit3(m)


def closest_on_triangle(p, a, b, c):
    """Ericson, as walk.rs (float)."""
    ab, ac, ap = sub3(b, a), sub3(c, a), sub3(p, a)
    d1, d2 = dot3(ab, ap), dot3(ac, ap)
    if d1 <= 0 and d2 <= 0:
        return a
    bp = sub3(p, b)
    d3, d4 = dot3(ab, bp), dot3(ac, bp)
    if d3 >= 0 and d4 <= d3:
        return b
    vc = d1 * d4 - d3 * d2
    if vc <= 0 and d1 >= 0 and d3 <= 0:
        return madd3(a, ab, d1 / (d1 - d3))
    cp = sub3(p, c)
    d5, d6 = dot3(ab, cp), dot3(ac, cp)
    if d6 >= 0 and d5 <= d6:
        return c
    vb = d5 * d2 - d1 * d6
    if vb <= 0 and d2 >= 0 and d6 <= 0:
        return madd3(a, ac, d2 / (d2 - d6))
    va = d3 * d6 - d5 * d4
    if va <= 0 and (d4 - d3) >= 0 and (d5 - d6) >= 0:
        return madd3(b, sub3(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))
    den = 1.0 / (va + vb + vc)
    return add3(a, add3(mul3(ab, vb * den), mul3(ac, vc * den)))


def near_cells(M, p, tol=1e-9):
    """Cells that have a face within `tol` of p: the cells a `locate` of p may return."""
    out = set()
    for fi, j, t in M.all_tris:
        q = closest_on_triangle(p, *t.pts)
        if norm3(sub3(p, q)) <= tol:
            f = M.faces[fi]
            out.add(f.left)
            if f.right != NONE:
                out.add(f.right)
    return sorted(out)


def back_off(M, Q, d, L):
    """P0 = fl(Q - L d), shrunk until it is inside the mesh (exact locate)."""
    for _ in range(8):
        P0 = madd3(Q, d, -L)
        if locate_exact(M, frs(P0)) != NONE:
            return P0, L
        L /= 2
    return None, L


def surface_height(face, t):
    """Height over the mean plane per unit radius of the fan surface along the in-plane unit direction t (or None)."""
    n = face.nrm
    apex = face.apex
    for tr in face.tris:
        a, b = sub3(tr.pts[0], apex), sub3(tr.pts[1], apex)
        # t = alpha a + beta b (in the mean plane approximately): solve with the 2x2 normal equations
        aa, ab, bb = dot3(a, a), dot3(a, b), dot3(b, b)
        ta, tb = dot3(t, a), dot3(t, b)
        det = aa * bb - ab * ab
        if det == 0:
            continue
        al, be = (ta * bb - tb * ab) / det, (tb * aa - ta * ab) / det
        if al >= 0 and be >= 0:
            nt = unit3(tr.n if False else cross3(sub3(tr.pts[1], tr.pts[0]), sub3(tr.pts[2], tr.pts[0])))
            nn = dot3(nt, n)
            return -dot3(nt, t) / nn
    return None


def gen(M, case, seed, kind, i):
    r = rng_for(seed, case, kind, i)
    sp = dict(kind=kind, i=i, limits=(), scatter=None, starts=None)
    wf = M.faces[r.choice(M.warped)]
    n, e1, e2 = frame(wf)
    apex = wf.apex
    L = r.uniform(0.3, 0.9)
    cphi, sphi = circle(r)
    tang = add3(mul3(e1, cphi), mul3(e2, sphi))
    tau = tilt_of(r)
    if kind in ("apex", "limit", "start_apex"):
        d = unit3(add3(tang, mul3(n, tau)))
        if r.random() < 0.5:
            d = mul3(d, -1.0)
        Q = apex
    elif kind in ("spoke", "start_spoke"):
        k = r.randrange(len(wf.ring))
        s = unit3(sub3(M.verts[wf.ring[k]], apex))
        m = perp_unit(r, s)
        d = unit3(add3(mul3(s, r.choice((-1, 1))), mul3(m, tau)))
        Q = apex
        if kind == "start_spoke":
            a = r.uniform(0.1, 0.9)
            Q = add3(apex, mul3(sub3(M.verts[wf.ring[k]], apex), a))
    elif kind == "triplane":
        tr = r.choice(wf.tris)
        a, b, c = tr.pts
        u1, u2 = r.random(), r.random()
        if u1 + u2 > 1:
            u1, u2 = 1 - u1, 1 - u2
        Q = add3(a, add3(mul3(sub3(b, a), u1), mul3(sub3(c, a), u2)))
        nt = unit3(cross3(sub3(b, a), sub3(c, a)))
        e = unit3(sub3(b, a))
        cph, sph = circle(r)
        inpl = add3(mul3(e, cph), mul3(cross3(nt, e), sph))
        d = unit3(add3(inpl, mul3(nt, tau)))
    elif kind == "parallel":
        off = r.choice((-1, 1)) * log_uniform(r, -12, -3)
        Q = add3(apex, mul3(n, off))
        d = unit3(add3(tang, mul3(n, tau)))
    elif kind == "touch":
        h = None
        for _ in range(20):
            cph, sph = circle(r)
            tang = add3(mul3(e1, cph), mul3(e2, sph))
            h = surface_height(wf, tang)
            if h is not None and abs(h) > 1e-6:
                break
        if h is None or abs(h) <= 1e-6:
            return None
        lo, hi = 1e-9, 0.9 * abs(h)
        if hi <= lo:
            return None
        tau = r.choice((-1, 1)) * log_between(r, lo, hi)
        d = unit3(add3(tang, mul3(n, tau)))
        Q = apex
    elif kind in ("edge", "start_edge"):
        if not M.edges:
            return None
        E = r.choice(M.edges)
        al = r.uniform(0.2, 0.8)
        Q = add3(E["a"], mul3(sub3(E["b"], E["a"]), al))
        base = r.choice(E["dirs"])
        ax = unit3(sub3(E["b"], E["a"]))
        base = unit3(base)
        if r.random() < 0.5:
            base = unit3(add3(base, mul3(ax, r.uniform(-0.5, 0.5))))
        m = perp_unit(r, base)
        d = unit3(add3(base, mul3(m, tau)))
    elif kind == "scatter":
        a = r.uniform(0, 1)
        k = r.randrange(len(wf.ring))
        Q = add3(apex, mul3(sub3(M.verts[wf.ring[k]], apex), 0.6 * a))
        cang, sang = arc1(r)
        dd = add3(mul3(n, cang), mul3(tang, sang))
        d = unit3(dd if r.random() < 0.5 else mul3(dd, -1.0))
        circ = circle(r)
        sp["scatter"] = dict(face=wf.ix, circ=circ, tau=tilt_of(r), flip=r.random() < 0.5)
        sp["wf"] = wf.ix
        sp["Q"] = Q
    else:
        return None
    if kind.startswith("start"):
        P0 = Q
        sp["starts"] = near_cells(M, P0)
        if not sp["starts"]:
            return None
    else:
        P0, L = back_off(M, Q, d, L)  # L: the distance actually used (limits follow it)
        if P0 is None:
            return None
        sp["starts"] = [locate_exact(M, frs(P0))]
        if sp["starts"][0] == NONE:
            return None
    if kind == "limit":
        d1 = r.choice((-1, 1)) * log_uniform(r, -16, -9)
        d2 = log_uniform(r, -9, -4)
        sp["limits"] = (L + d1, L + d1 + d2)
    sp["P0"], sp["d"] = P0, d
    return sp


def scatter_dir(M, spec):
    sc = spec
    f = M.faces[sc["face"]]
    n, e1, e2 = frame(f)
    t = add3(mul3(e1, sc["circ"][0]), mul3(e2, sc["circ"][1]))
    d = unit3(add3(t, mul3(n, sc["tau"])))
    return mul3(d, -1.0) if sc["flip"] else d


# ---- W6-16: lines at the boundary of the mesh. No libm: + - * / and sqrt only (IEEE: the same bits everywhere) ------

WHERE = ["face", "edge", "vertex", "apex"]
BOUND_KINDS = ([f"start_boundary/{w}/{d}" for w in WHERE for d in ("in", "tan", "tantilt", "out")]
               + [f"enter_outside/{w}/{h}" for w in WHERE for h in ("aim", "graze")]
               + [f"reflect/{w}" for w in WHERE] + ["in_face/start", "in_face/through", "audit", "gate"]
               + [f"touch_hull/{w}/{c}/{d}" for w in ("apex", "vertex", "edge") for c in ("inside", "enter", "graze")
                  for d in ("exact", "near")]
               + [f"touch_hull/{w}/cross/{d}" for w in ("apex", "vertex", "edge") for d in ("exact", "near")])
NONCONVEX = ("e", "f")  # the geometries whose hull is not convex: only they have `inside` and `enter` contacts
TINY = Fr(1, 2 ** 30)
DEC = (1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2)


def _tilt(r):
    return r.choice((-1, 1)) * r.choice(DEC) * r.uniform(1, 10)


def _ball(r):
    while True:
        v = (r.uniform(-1, 1), r.uniform(-1, 1), r.uniform(-1, 1))
        if 0.1 < dot3(v, v) <= 1:
            return unit3(v)


def _bbox(M):
    return [min(p[i] for p in M.verts) for i in range(3)], [max(p[i] for p in M.verts) for i in range(3)]


def boundary_point(M, r, where, hull=False):
    """(point, outward unit normal of the triangle it is on, a unit edge vector of that triangle) on a boundary face.
    hull=True: edges and vertices are those of the bounding box where the mesh is a box."""
    bfaces = [f for f in M.faces if f.right == NONE]
    f = r.choice(bfaces)
    if where == "apex":
        pool = [f for f in bfaces if f.apex is not None and not f.planar] or [f for f in bfaces if f.apex is not None]
        f = r.choice(pool)
    k = r.randrange(len(f.tris))
    a, b = f.ring[k], f.ring[(k + 1) % len(f.ring)]
    if hull and where in ("edge", "vertex"):
        lo, hi = _bbox(M)
        ext = lambda p, i: p[i] == lo[i] or p[i] == hi[i]
        pool = []
        for g in bfaces:
            for i in range(len(g.ring)):
                u, v = g.ring[i], g.ring[(i + 1) % len(g.ring)]
                pu, pv = M.verts[u], M.verts[v]
                if where == "edge" and sum(pu[c] == pv[c] and ext(pu, c) for c in range(3)) >= 2:
                    pool.append((g, i if len(g.ring) > 3 else 0, u, v))
                if where == "vertex" and all(ext(pu, c) for c in range(3)):
                    pool.append((g, i if len(g.ring) > 3 else 0, u, v))
        if pool:
            f, k, a, b = r.choice(pool)
    pts = f.tris[k].pts
    n = unit3(cross3(sub3(pts[1], pts[0]), sub3(pts[2], pts[0])))
    if dot3(n, f.nrm) < 0:
        n = mul3(n, -1.0)
    if where == "apex":
        q = f.apex
    elif where == "face":
        u1, u2 = r.random(), r.random()
        if u1 + u2 > 1:
            u1, u2 = 1 - u1, 1 - u2
        q = add3(pts[0], add3(mul3(sub3(pts[1], pts[0]), u1), mul3(sub3(pts[2], pts[0]), u2)))
    elif where == "edge":
        q = add3(M.verts[a], mul3(sub3(M.verts[b], M.verts[a]), r.uniform(0.1, 0.9)))
    else:
        q = M.verts[a]
    return q, n, unit3(sub3(pts[1], pts[0]))


def fixed_lines(M, kind):
    """The audit's 1,728 lines and the gate's cases on geometry (b). cos and sin come from a table (bits of one machine)."""
    from angles import AUDIT, GATE

    def clip(o, d):
        t0, t1 = -math.inf, math.inf
        for k, (lo, hi) in enumerate(((-1, 1), (-1, 1), (0, 1))):
            if d[k] == 0:
                if o[k] < lo or o[k] > hi:
                    return None
            else:
                a, b = (lo - o[k]) / d[k], (hi - o[k]) / d[k]
                if a > b:
                    a, b = b, a
                t0, t1 = max(t0, a), min(t1, b)
        return (t0, t1) if t0 < t1 else None

    out = []
    for f in M.faces:
        if f.right == NONE:
            continue
        ap, nrm = f.apex, f.nrm
        u = unit3(cross3(nrm, (0.0, 0.0, 1.0)))
        v = cross3(nrm, u)
        if kind == "audit":
            for c, s in AUDIT:
                for eps in (0.0, 1e-9, 1e-3):
                    for off in (0.0, 1e-13, 1e-9, 1e-7, 1e-5, 1e-3):
                        d = unit3(add3(add3(mul3(u, c), mul3(v, s)), mul3(nrm, eps)))
                        side = unit3(cross3(d, nrm))
                        base = add3(add3(ap, mul3(side, off * 0.6)), mul3(nrm, off * 0.8))
                        cl = clip(base, d)
                        if cl:
                            out.append((madd3(base, d, cl[0]), d))
        else:
            tang = unit3(add3(mul3(u, GATE[0]), mul3(v, GATE[1])))
            off = lambda p, k: add3(p, mul3(nrm, k))
            for o, d in ((ap, unit3(off(tang, 1e-3))), (off(ap, 1e-3), tang), (off(ap, -1e-3), tang), (ap, tang)):
                cl = clip(o, d)
                out.append((madd3(o, d, cl[0]), d))
            out.append((ap, tang))
            out.append((ap, mul3(tang, -1.0)))
    return out


def _at(o, d, s):
    return (o[0] + s * d[0], o[1] + s * d[1], o[2] + s * d[2])


def hull_point(M, r, where):
    """(point q on a boundary face, unit normal of one triangle there, two unit in-plane vectors): the apex of a warped
    boundary face, a boundary vertex, or a point on a ring edge or a fan spoke of a boundary face."""
    faces = [f for f in M.faces if f.right == NONE and f.apex is not None and not f.planar]
    if where != "apex":
        faces = [f for f in M.faces if f.right == NONE]
    elif not faces:  # no warped boundary face (geometries (a) to (d), and every geometry at warp 0): a planar one's apex
        faces = [f for f in M.faces if f.right == NONE and f.apex is not None]
    if not faces:
        return None
    f = r.choice(faces)
    k = r.randrange(len(f.tris))
    pts = f.tris[k].pts
    n = unit3(cross3(sub3(pts[1], pts[0]), sub3(pts[2], pts[0])))
    if where == "apex":
        q, n = f.apex, f.nrm
    elif where == "vertex":
        q = M.verts[f.ring[k]]
    else:
        a = M.verts[f.ring[k]]
        b = M.verts[f.ring[(k + 1) % len(f.ring)]] if f.apex is None or r.random() < 0.5 else f.apex
        t = r.choice((0.25, 0.5, 0.75))
        q = add3(a, mul3(sub3(b, a), t))
        e = [Fr(b[c]) - Fr(a[c]) for c in range(3)]
        if any(Fr(q[c]) - Fr(a[c]) != Fr(t) * e[c] for c in range(3)):
            return None  # the rounded point is not on the edge
    e1 = unit3(cross3(n, (1.0, 0.0, 0.0) if abs(n[0]) < 0.9 else (0.0, 1.0, 0.0)))
    return q, n, e1, cross3(n, e1)


def gen_touch(M, r, where, case_, how):
    """A line that holds a point q of the hull exactly or nearly. TOUCHES (the line is on the same side of the mesh just
    before and just after q): `inside`: it starts in the mesh and is in it all the way to q (contact from inside); `enter`:
    it starts outside, enters, and then touches from inside (both need a hull that is not convex); `graze`: it starts
    outside and is outside on both sides of q (any hull). CROSSES: `cross`: it is outside from its start to q and in the
    mesh just after q, so it ENTERS at q. how = `exact`: the float pair (P0, fl(P0 + d)) has fl(P0 + d) == q and d == q - P0 in rationals, so the
    line holds q exactly (d is NOT a unit vector); `near`: d = unit3(q - P0), the line misses q by about a rounding."""
    for _ in range(200):
        h = hull_point(M, r, where)
        if h is None:
            continue
        q, n, e1, e2 = h
        while True:
            a, b = r.uniform(-1, 1), r.uniform(-1, 1)
            if 0.01 < a * a + b * b <= 1:
                break
        tau = r.choice((0.0, 0.0, _tilt(r), r.uniform(-0.3, 0.3)))
        v = unit3(add3(add3(mul3(e1, a), mul3(e2, b)), mul3(n, tau)))
        P0 = tuple(round(x * 2 ** 20) / 2 ** 20 for x in madd3(q, v, -r.uniform(0.3, 0.9)))
        d = sub3(q, P0)
        of, qf = frs(P0), frs(q)
        u = sub3(qf, of)
        if frs(d) != u or frs(add3(P0, d)) != qf:
            continue
        try:
            before = locate_exact(M, _at(of, u, 1 - TINY))
            after = locate_exact(M, _at(of, u, 1 + TINY))
            c0 = locate_exact(M, of)
        except ArithmeticError:
            continue
        # outside (just before q, just after q): a touch keeps the side, a crossing enters
        want = {"inside": (False, False), "enter": (False, False), "graze": (True, True), "cross": (True, False)}[case_]
        if (before == NONE, after == NONE) != want:
            continue
        if (case_ == "inside") != (c0 != NONE):
            continue
        ref = reference(M, P0, add3(P0, d))
        if ref.insurface or ref.ambig:
            continue
        pts = [Fr(0)] + [s for s in ref.crit if s < 1] + [Fr(1)]
        inside_ = [locate_exact(M, _at(of, u, (x + y) / 2)) != NONE for x, y in zip(pts, pts[1:])]
        if case_ == "inside" and not all(inside_):
            continue
        if case_ in ("graze", "cross") and any(inside_):  # all intervals up to q
            continue
        if case_ == "enter" and (True not in inside_ or not all(inside_[inside_.index(True):])):
            continue
        if how == "near":
            d = unit3(d)
        return dict(P0=P0, d=d, reflect=False, starts=[c0], scale=how == "exact", q=q)
    return None


def gen_bound(M, case, seed, kind, i):
    """One line at the boundary: dict(P0, d, starts, reflect). starts holds NONE when `locate` may say outside."""
    if kind in ("audit", "gate"):
        P0, d = fixed_lines(M, kind)[i]
        return dict(P0=P0, d=d, reflect=False, starts=near_cells(M, P0, 1e-6) + [NONE])
    r = rng_for(seed, case, kind, i)
    part = kind.split("/")
    where = part[1]
    if part[0] == "touch_hull":
        if part[2] in ("inside", "enter") and M.name not in NONCONVEX:
            return None
        return gen_touch(M, r, where, part[2], part[3])
    if part[0] == "start_boundary":
        q, n, e1 = boundary_point(M, r, where)
        e2 = cross3(n, e1)
        while True:
            a, b = r.uniform(-1, 1), r.uniform(-1, 1)
            if 0.01 < a * a + b * b <= 1:
                break
        tang = add3(mul3(e1, a), mul3(e2, b))
        how = part[2]
        if how == "tan" and i % 3 == 0:
            tang = mul3(e1, r.choice((-1.0, 1.0)))  # along the edge itself
        tang = unit3(tang)
        if how == "tan":
            d = tang
        elif how == "tantilt":
            d = unit3(add3(tang, mul3(n, _tilt(r))))
        else:
            ca = r.uniform(0.05, 1) * (-1.0 if how == "in" else 1.0)
            d = unit3(add3(mul3(tang, r.uniform(0, 1)), mul3(n, ca)))
        return dict(P0=q, d=d, reflect=False, starts=near_cells(M, q, 1e-6) + [NONE])
    if part[0] == "enter_outside":
        lo, hi = _bbox(M)
        ctr = tuple((lo[k] + hi[k]) / 2 for k in range(3))
        for _ in range(40):
            q, n, _e = boundary_point(M, r, where, hull=True)
            L = r.uniform(0.3, 0.9)
            if part[2] == "aim":
                m = _ball(r)
                if dot3(m, n) < 0:
                    m = mul3(m, -1.0)
                P0 = madd3(q, m, L)
                d = unit3(sub3(q, P0))
            else:
                rad = unit3(sub3(q, ctr))
                m = _ball(r)
                m = unit3(sub3(m, mul3(rad, dot3(m, rad))))
                d = unit3(add3(m, mul3(rad, r.choice((0.0, _tilt(r))))))
                P0 = madd3(q, d, -L)
            try:
                if locate_exact(M, frs(P0)) == NONE:
                    return dict(P0=P0, d=d, reflect=False, starts=[NONE])
            except ArithmeticError:
                pass
        return None
    if part[0] == "in_face":
        # a line that runs IN a planar face (interior or boundary): the exact zero of the whole triangle
        for _ in range(40):
            f = r.choice([f for f in M.faces if f.planar])
            t = r.choice(f.tris)
            a_, b_, c_ = t.pts
            u1, u2 = r.random(), r.random()
            if u1 + u2 > 1:
                u1, u2 = 1 - u1, 1 - u2
            q = add3(a_, add3(mul3(sub3(b_, a_), u1), mul3(sub3(c_, a_), u2)))
            e1 = unit3(sub3(b_, a_))
            e2 = cross3(unit3(cross3(sub3(b_, a_), sub3(c_, a_))), e1)
            ca, sa = circle(r)
            d = e1 if r.random() < 0.25 else unit3(add3(mul3(e1, ca), mul3(e2, sa)))
            P0 = q if part[1] == "start" else madd3(q, d, -r.uniform(0.3, 0.9))
            P1 = add3(P0, d)
            if not surface_stretches(M, frs(P0), sub3(frs(P1), frs(P0))):
                continue  # rounding took the line out of the plane
            if part[1] == "start":
                return dict(P0=P0, d=d, reflect=False, starts=near_cells(M, P0, 1e-6) + [NONE])
            try:
                return dict(P0=P0, d=d, reflect=False, starts=[locate_exact(M, frs(P0))])
            except ArithmeticError:
                continue
        return None
    lo, hi = _bbox(M)
    for _ in range(60):
        q, n, _e = boundary_point(M, r, where)
        P0 = tuple(r.uniform(lo[k], hi[k]) for k in range(3))
        c = locate_exact(M, frs(P0))
        if c != NONE:
            d = unit3(sub3(q, P0))
            return dict(P0=P0, d=d, reflect=True, starts=[c])
    return None
