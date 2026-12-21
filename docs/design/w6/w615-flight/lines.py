"""W6-15 PROTOA: seeded generators of the test lines (all from random.Random seeded by (seed, case, kind, index))."""
import zlib
from core import *
from reference import locate_exact

KINDS = ["apex", "spoke", "triplane", "parallel", "touch", "edge", "start_apex", "start_spoke", "start_edge", "limit", "scatter"]


def rng_for(seed, case, kind, i):
    return random.Random(zlib.crc32(f"{seed}/{case}/{kind}/{i}".encode()))


def frame(face):
    n = face.nrm
    a = (1.0, 0.0, 0.0) if abs(n[0]) < 0.9 else (0.0, 1.0, 0.0)
    e1 = unit3(cross3(n, a))
    e2 = cross3(n, e1)
    return n, e1, e2


def tilt_of(r):
    return r.choice((-1, 1)) * 10 ** r.uniform(-9, -1)


def rand_unit(r):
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
    phi = r.uniform(0, 2 * math.pi)
    tang = add3(mul3(e1, math.cos(phi)), mul3(e2, math.sin(phi)))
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
        ph = r.uniform(0, 2 * math.pi)
        inpl = add3(mul3(e, math.cos(ph)), mul3(cross3(nt, e), math.sin(ph)))
        d = unit3(add3(inpl, mul3(nt, tau)))
    elif kind == "parallel":
        off = r.choice((-1, 1)) * 10 ** r.uniform(-12, -3)
        Q = add3(apex, mul3(n, off))
        d = unit3(add3(tang, mul3(n, tau)))
    elif kind == "touch":
        h = None
        for _ in range(20):
            ph = r.uniform(0, 2 * math.pi)
            tang = add3(mul3(e1, math.cos(ph)), mul3(e2, math.sin(ph)))
            h = surface_height(wf, tang)
            if h is not None and abs(h) > 1e-6:
                break
        if h is None or abs(h) <= 1e-6:
            return None
        lo, hi = 1e-9, 0.9 * abs(h)
        if hi <= lo:
            return None
        tau = r.choice((-1, 1)) * 10 ** r.uniform(math.log10(lo), math.log10(hi))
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
        ang = r.uniform(0, 1.0)
        dd = add3(mul3(n, math.cos(ang)), mul3(tang, math.sin(ang)))
        d = unit3(dd if r.random() < 0.5 else mul3(dd, -1.0))
        ph2 = r.uniform(0, 2 * math.pi)
        sp["scatter"] = dict(face=wf.ix, phi=ph2, tau=tilt_of(r), flip=r.random() < 0.5)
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
        d1 = r.choice((-1, 1)) * 10 ** r.uniform(-16, -9)
        d2 = 10 ** r.uniform(-9, -4)
        sp["limits"] = (L + d1, L + d1 + d2)
    sp["P0"], sp["d"] = P0, d
    return sp


def scatter_dir(M, spec):
    sc = spec
    f = M.faces[sc["face"]]
    n, e1, e2 = frame(f)
    t = add3(mul3(e1, math.cos(sc["phi"])), mul3(e2, math.sin(sc["phi"])))
    d = unit3(add3(t, mul3(n, sc["tau"])))
    return mul3(d, -1.0) if sc["flip"] else d
