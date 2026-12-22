"""W6-15 PROTOA: exact arithmetic, the mesh model and the fan crossings (python 3 standard library only).

FLOAT in the prototype (what the tracker holds as f64): vertex coordinates, apex, positions, directions, the rebuilt
line pair (o, o2 = fl(o + d)), parameters of today's rule, tie_width, tolerances.
EXACT (what the tracker decides with exact predicates): the edge signs of the fan (orient3d of the line pair and an edge,
zeros resolved by a symbolic perturbation of the surface vertices, see `es`), and, only for the flight rule, the
crossing parameters and their order (the extra exactness the proposal needs).
"""
import math
import random
from fractions import Fraction as Fr

EPS = 2.0 ** -52
TOL = 1e-6  # tol.linear of sm-geom-api (default); used by today's rule only
PLANARITY_TOL = 1e-9
GRAZE_COS = 1e-9
EPSIL = Fr(1, 2 ** 400)  # numeric stand-in of the symbolic epsilon of the perturbation
NONE = -1
STATS = [0, 0, 0, 0, 0]  # edge-sign calls, exact fallbacks, perturbed (exact-zero) calls, exact parameters, tie-break parameters


def sub3(a, b): return (a[0] - b[0], a[1] - b[1], a[2] - b[2])
def add3(a, b): return (a[0] + b[0], a[1] + b[1], a[2] + b[2])
def mul3(a, s): return (a[0] * s, a[1] * s, a[2] * s)
def dot3(a, b): return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
def cross3(a, b): return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
def norm3(a): return math.sqrt(dot3(a, a))
def unit3(a):
    n = norm3(a)
    return (a[0] / n, a[1] / n, a[2] / n)
def madd3(a, b, s): return (a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s)
def linf(a): return max(abs(a[0]), abs(a[1]), abs(a[2]))
def frs(p): return (Fr(p[0]), Fr(p[1]), Fr(p[2]))


def tie_width(o, t):
    """The tracker's `tie_width(o, t)`."""
    return 64.0 * EPS * (1.0 + min(abs(t), 1e300) + linf(o))


_W = {}


def pert(vid):
    """Fixed symbolic perturbation direction of vertex `vid` (depends on the id only)."""
    w = _W.get(vid)
    if w is None:
        r = random.Random(1000003 * vid + 17)
        w = tuple(Fr(r.randint(1, 1 << 20) * (1 if r.random() < 0.5 else -1)) for _ in range(3))
        _W[vid] = w
    return w


class Line:
    """The line through the two floats (o, o2). Exact data: `of`, `dex` = o2 - o as rationals. Parameters `s` are in
    units of `dex` (p(s) = o + s dex); `uf` is the float u = o2 - o (what the tracker would hold); `un` = |uf|."""

    def __init__(self, o, d):
        self.o = tuple(o)
        self.d = tuple(d)
        self.o2 = (o[0] + d[0], o[1] + d[1], o[2] + d[2])  # fl(o + d), component-wise
        self.of = frs(self.o)
        self.dex = (Fr(self.o2[0]) - self.of[0], Fr(self.o2[1]) - self.of[1], Fr(self.o2[2]) - self.of[2])
        self.uf = sub3(self.o2, self.o)
        self.un = norm3(self.uf)
        self.dd = self.dex[0] * self.dex[0] + self.dex[1] * self.dex[1] + self.dex[2] * self.dex[2]
        self.cache = {}
        self.sos = False  # W6-16: order a triangle the line lies IN by its perturbed crossing (flight2x)


def es(line, ia, pa, ib, pb, perturb=True):
    """Sign of d.((a - o) x (b - o)) for the line pair; antisymmetric in (a, b). Float filter, then exact; an exact
    zero is resolved by displacing every vertex v by EPSIL * pert(v) (consistent for all callers: the line is crossed
    against ONE perturbed surface). With perturb=False an exact zero is returned as 0."""
    STATS[0] += 1
    o = line.o
    d = sub3(line.o2, o)
    x = sub3(pa, o)
    y = sub3(pb, o)
    c = cross3(x, y)
    s = d[0] * c[0] + d[1] * c[1] + d[2] * c[2]
    perm = (abs(d[0]) * (abs(x[1] * y[2]) + abs(x[2] * y[1])) + abs(d[1]) * (abs(x[2] * y[0]) + abs(x[0] * y[2]))
            + abs(d[2]) * (abs(x[0] * y[1]) + abs(x[1] * y[0])))
    if abs(s) > 1e-14 * perm:
        return 1 if s > 0 else -1
    STATS[1] += 1
    of, dx = line.of, line.dex
    xa = (Fr(pa[0]) - of[0], Fr(pa[1]) - of[1], Fr(pa[2]) - of[2])
    xb = (Fr(pb[0]) - of[0], Fr(pb[1]) - of[1], Fr(pb[2]) - of[2])
    v = _sdet(dx, xa, xb)
    if v != 0:
        return 1 if v > 0 else -1
    if not perturb:
        return 0
    STATS[2] += 1
    wa, wb = pert(ia), pert(ib)
    xa = tuple(xa[i] + EPSIL * wa[i] for i in range(3))
    xb = tuple(xb[i] + EPSIL * wb[i] for i in range(3))
    v = _sdet(dx, xa, xb)
    if v == 0:
        raise ArithmeticError("perturbation did not resolve a zero")
    return 1 if v > 0 else -1


def _sdet(d, x, y):
    return (d[0] * (x[1] * y[2] - x[2] * y[1]) + d[1] * (x[2] * y[0] - x[0] * y[2]) + d[2] * (x[0] * y[1] - x[1] * y[0]))


class Face:
    pass


class Mesh:
    """Cells bounded by faces; a face is a ring (loop normal from `left` to `right`, `right` = NONE outside), tracked
    through its fan (a_i, a_j, apex) about the float vertex mean (3-rings: one triangle)."""

    def __init__(self, name, verts, faces, nc):
        self.name = name
        self.verts = verts
        self.nc = nc
        self.faces = []
        for fi, (ring, left, right) in enumerate(faces):
            f = Face()
            f.ring, f.left, f.right, f.ix = ring, left, right, fi
            n = len(ring)
            pts = [verts[v] for v in ring]
            s = (0.0, 0.0, 0.0)
            for p in pts:
                s = add3(s, p)
            f.apex = mul3(s, 1.0 / n) if n > 3 else None
            f.aid = len(verts) + fi
            a = (0.0, 0.0, 0.0)
            if n > 3:
                for i in range(n):
                    p, q = pts[i], pts[(i + 1) % n]
                    a = add3(a, mul3(cross3(sub3(p, f.apex), sub3(q, f.apex)), 0.5))
            else:
                a = mul3(cross3(sub3(pts[1], pts[0]), sub3(pts[2], pts[0])), 0.5)
            ln = norm3(a)
            nrm = mul3(a, 1.0 / ln)
            f.nrm = nrm
            ref = f.apex if n > 3 else pts[0]
            f.d = dot3(nrm, ref)
            lo = [min(p[i] for p in pts) for i in range(3)]
            hi = [max(p[i] for p in pts) for i in range(3)]
            diam = norm3(sub3(tuple(hi), tuple(lo)))
            dev = max(abs(dot3(nrm, p) - f.d) for p in pts)
            f.planar = n == 3 or dev <= PLANARITY_TOL * diam
            f.tris = []
            if n == 3:
                f.tris.append(self._tri((ring[0], ring[1], ring[2]), (pts[0], pts[1], pts[2])))
            else:
                for i in range(n):
                    j = (i + 1) % n
                    f.tris.append(self._tri((ring[i], ring[j], f.aid), (pts[i], pts[j], f.apex)))
            self.faces.append(f)
        self.cell_faces = [[] for _ in range(nc)]
        for f in self.faces:
            self.cell_faces[f.left].append(f.ix)
            if f.right != NONE:
                self.cell_faces[f.right].append(f.ix)
        # all-planar convex cells take today's Cyrus-Beck path (checked like build.rs, planes of the faces)
        self.convex = []
        for c in range(nc):
            fs = [self.faces[i] for i in self.cell_faces[c]]
            ok = all(f.planar for f in fs)
            if ok:
                allp = [p for f in fs for p in (verts[v] for v in f.ring)]
                diam = norm3(sub3(tuple(max(p[i] for p in allp) for i in range(3)), tuple(min(p[i] for p in allp) for i in range(3))))
                ctol = PLANARITY_TOL * diam
                for f in fs:
                    sg = 1.0 if f.left == c else -1.0
                    for g in fs:
                        for v in g.ring:
                            if sg * (dot3(f.nrm, verts[v]) - f.d) > ctol:
                                ok = False
            self.convex.append(ok)
        self.any_nonplanar = any(not f.planar for f in self.faces)
        self.nonplanar_cell = [any(not self.faces[i].planar for i in self.cell_faces[c]) for c in range(nc)]
        self.all_tris = [(f.ix, j, t) for f in self.faces for j, t in enumerate(f.tris)]

    @staticmethod
    def _tri(ids, pts):
        A, B, C = frs(pts[0]), frs(pts[1]), frs(pts[2])
        e1 = (B[0] - A[0], B[1] - A[1], B[2] - A[2])
        e2 = (C[0] - A[0], C[1] - A[1], C[2] - A[2])
        n = (e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0])
        t = Face()
        t.ids, t.pts, t.A, t.B, t.C, t.n = ids, pts, A, B, C, n
        t.bb = [(min(p[i] for p in pts) - 1e-9, max(p[i] for p in pts) + 1e-9) for i in range(3)]
        return t

    def other(self, f, c):
        fa = self.faces[f]
        return fa.right if fa.left == c else fa.left

    # ---- fan crossings (the tracker's face_crossings, exact predicates) --------------------------------------
    def crossings(self, line, f):
        """List of (tri_index, along) for the fan triangles of face f crossed by the line pair. Cached per line."""
        r = line.cache.get(f)
        if r is not None:
            return r
        fa = self.faces[f]
        out = []
        if len(fa.ring) == 3:
            t = fa.tris[0]
            (ia, ib, ic), (pa, pb, pc) = t.ids, t.pts
            s0 = es(line, ia, pa, ib, pb)
            s1 = es(line, ib, pb, ic, pc)
            if s0 == s1 and es(line, ic, pc, ia, pa) == s1:
                out.append((0, s0 > 0))
        else:
            n = len(fa.ring)
            sp = [es(line, fa.ring[i], self.verts[fa.ring[i]], fa.aid, fa.apex) for i in range(n)]
            for i in range(n):
                j = (i + 1) % n
                if sp[j] == -sp[i]:
                    ring = es(line, fa.ring[i], self.verts[fa.ring[i]], fa.ring[j], self.verts[fa.ring[j]])
                    if ring == sp[j]:
                        out.append((i, ring > 0))
        line.cache[f] = out
        return out

    def tri_s(self, line, f, j):
        """Exact parameter (units of dex) of the plane intersection of fan triangle j of face f; for a triangle the
        line runs in the plane of (n.d = 0) the parameter of the centroid's projection, like the tracker's fallback."""
        STATS[3] += 1
        t = self.faces[f].tris[j]
        nd = t.n[0] * line.dex[0] + t.n[1] * line.dex[1] + t.n[2] * line.dex[2]
        of = line.of
        if nd == 0:
            if line.sos and t.n[0] * (t.A[0] - of[0]) + t.n[1] * (t.A[1] - of[1]) + t.n[2] * (t.A[2] - of[2]) == 0:
                return self.tri_s_eps(line, f, j)
            c = tuple((t.A[i] + t.B[i] + t.C[i]) / 3 for i in range(3))
            return ((c[0] - of[0]) * line.dex[0] + (c[1] - of[1]) * line.dex[1] + (c[2] - of[2]) * line.dex[2]) / line.dd
        return (t.n[0] * (t.A[0] - of[0]) + t.n[1] * (t.A[1] - of[1]) + t.n[2] * (t.A[2] - of[2])) / nd

    def tri_s_eps(self, line, f, j):
        """Parameter on the symbolically perturbed triangle (numeric EPSIL): breaks exact ties between events in the
        order of the perturbed line L_eps (the order a tracker with SoS would have)."""
        STATS[4] += 1
        t = self.faces[f].tris[j]
        P = []
        for v, p in zip(t.ids, t.pts):
            w = pert(v)
            P.append(tuple(Fr(p[i]) + EPSIL * w[i] for i in range(3)))
        A, B, C = P
        e1 = sub3(B, A)
        e2 = sub3(C, A)
        n = cross3(e1, e2)
        nd = dot3(n, line.dex)
        of = line.of
        if nd == 0:
            return Fr(0)
        return dot3(n, sub3(A, of)) / nd
