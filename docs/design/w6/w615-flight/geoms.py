"""W6-15 PROTOA: the four constructed geometries (a) to (d). Public, constructed meshes only."""
import random
from core import *

WARPS = [0.00775, 0.02, 0.05, 0.2]  # 0.00775: flatness cos = 1/sqrt(1+h^2) = 0.99997, the size of BEAVRS faces
OFFSETS = {"origin": (0.0, 0.0, 0.0), "offset": (100.1, 99.7, 0.3)}


class Builder:
    def __init__(self, off):
        self.off = off
        self.vix = {}
        self.verts = []
        self.faces = []  # (ring_points, left, right)
        self.ref = {}

    def vid(self, p):
        k = tuple(p)
        if k not in self.vix:
            self.vix[k] = len(self.verts)
            self.verts.append(tuple(self.off[i] + p[i] for i in range(3)))
        return self.vix[k]

    def face(self, ring, left, right):
        self.faces.append((ring, left, right))

    def finish(self, name, nc):
        """Orient every ring so that the loop normal points from `left` to `right` (reference point of the left cell
        on the negative side of the mean plane), then build the Mesh."""
        out = []
        for ring, left, right in self.faces:
            ids = [self.vid(p) for p in ring]
            pts = [self.verts[i] for i in ids]
            s = (0.0, 0.0, 0.0)
            for p in pts:
                s = add3(s, p)
            ap = mul3(s, 1.0 / len(pts))
            a = (0.0, 0.0, 0.0)
            for i in range(len(pts)):
                a = add3(a, cross3(sub3(pts[i], ap), sub3(pts[(i + 1) % len(pts)], ap)))
            r = tuple(self.off[i] + self.ref[left][i] for i in range(3))
            if dot3(a, sub3(r, ap)) > 0:
                ids = ids[::-1]
            out.append((ids, left, right))
        return Mesh(name, self.verts, out, nc)


def geom_a(h, off):
    """(a) one warped quad between two cells: A below, B above, in a box [-1,1]^2 x [-1,2]."""
    b = Builder(off)
    b.ref = {0: (0, 0, -0.5), 1: (0, 0, 1.0)}
    W = [(-1, -1, h), (1, -1, -h), (1, 1, h), (-1, 1, -h)]
    b.face(W, 0, 1)
    b.face([(-1, -1, -1), (1, -1, -1), (1, 1, -1), (-1, 1, -1)], 0, NONE)
    b.face([(-1, -1, 2), (1, -1, 2), (1, 1, 2), (-1, 1, 2)], 1, NONE)
    for k in range(4):
        p, q = W[k], W[(k + 1) % 4]
        b.face([(p[0], p[1], -1), (q[0], q[1], -1), q, p], 0, NONE)
        b.face([p, q, (q[0], q[1], 2), (p[0], p[1], 2)], 1, NONE)
    m = b.finish("a", 2)
    m.edges = []
    m.warped = [0]
    return m


def geom_b(delta, off):
    """(b) the slanted wedge block of the audit (W6-13): four wedges around the core (0,0,0)-(delta,0,1)."""
    b = Builder(off)
    R = [(1, 1), (-1, 1), (-1, -1), (1, -1)]
    c0, c1 = (0, 0, 0), (delta, 0, 1)
    for k in range(4):
        m = ((R[k][0] + R[(k + 1) % 4][0]) / 4.0, (R[k][1] + R[(k + 1) % 4][1]) / 4.0)
        b.ref[k] = (m[0], m[1], 0.5)
    for k in range(4):
        k1 = (k + 1) % 4
        bk, bk1 = (R[k][0], R[k][1], 0), (R[k1][0], R[k1][1], 0)
        tk, tk1 = (R[k][0], R[k][1], 1), (R[k1][0], R[k1][1], 1)
        b.face([c0, bk, bk1], k, NONE)
        b.face([c1, tk, tk1], k, NONE)
        b.face([bk, bk1, tk1, tk], k, NONE)
        # interior face at corner k between cell k-1 and cell k
        b.face([c0, bk, tk, c1], (k - 1) % 4, k)
    m = b.finish("b", 4)
    m.warped = [i for i, f in enumerate(m.faces) if f.right != NONE]  # by structure, so that warp 0 runs too
    core = (b.verts[b.vid(c0)], b.verts[b.vid(c1)])
    m.edges = [dict(a=core[0], b=core[1], dirs=[(0, -1, 0.0), (0, 1, 0.0), (1, 0, 0), (-1, 0, 0)])]
    return m


def geom_c(w, off):
    """(c) four cells around the edge (0,-1,0)-(0,1,0): the surface z = w x y (two warped faces, x>0 and x<0) crossed
    by the plane x = 0 (two planar faces). Lines through the edge from A (x>0, z>0) to C (x<0, z<0)."""
    b = Builder(off)
    b.ref = {0: (0.5, 0, 0.5), 1: (-0.5, 0, 0.5), 2: (-0.5, 0, -0.5), 3: (0.5, 0, -0.5)}  # A B C D
    g = lambda x, y: w * x * y
    b.face([(0, -1, 0), (0, 1, 0), (0, 1, 1), (0, -1, 1)], 0, 1)
    b.face([(0, -1, -1), (0, 1, -1), (0, 1, 0), (0, -1, 0)], 3, 2)
    b.face([(0, -1, 0), (1, -1, g(1, -1)), (1, 1, g(1, 1)), (0, 1, 0)], 0, 3)
    b.face([(-1, -1, g(-1, -1)), (0, -1, 0), (0, 1, 0), (-1, 1, g(-1, 1))], 1, 2)
    # A walls
    b.face([(0, -1, 1), (1, -1, 1), (1, 1, 1), (0, 1, 1)], 0, NONE)
    b.face([(1, -1, g(1, -1)), (1, 1, g(1, 1)), (1, 1, 1), (1, -1, 1)], 0, NONE)
    b.face([(0, -1, 0), (1, -1, g(1, -1)), (1, -1, 1), (0, -1, 1)], 0, NONE)
    b.face([(0, 1, 0), (1, 1, g(1, 1)), (1, 1, 1), (0, 1, 1)], 0, NONE)
    # B walls
    b.face([(-1, -1, 1), (0, -1, 1), (0, 1, 1), (-1, 1, 1)], 1, NONE)
    b.face([(-1, -1, g(-1, -1)), (-1, 1, g(-1, 1)), (-1, 1, 1), (-1, -1, 1)], 1, NONE)
    b.face([(-1, -1, g(-1, -1)), (0, -1, 0), (0, -1, 1), (-1, -1, 1)], 1, NONE)
    b.face([(-1, 1, g(-1, 1)), (0, 1, 0), (0, 1, 1), (-1, 1, 1)], 1, NONE)
    # C walls
    b.face([(-1, -1, -1), (0, -1, -1), (0, 1, -1), (-1, 1, -1)], 2, NONE)
    b.face([(-1, -1, -1), (-1, 1, -1), (-1, 1, g(-1, 1)), (-1, -1, g(-1, -1))], 2, NONE)
    b.face([(-1, -1, -1), (0, -1, -1), (0, -1, 0), (-1, -1, g(-1, -1))], 2, NONE)
    b.face([(-1, 1, -1), (0, 1, -1), (0, 1, 0), (-1, 1, g(-1, 1))], 2, NONE)
    # D walls
    b.face([(0, -1, -1), (1, -1, -1), (1, 1, -1), (0, 1, -1)], 3, NONE)
    b.face([(1, -1, -1), (1, 1, -1), (1, 1, g(1, 1)), (1, -1, g(1, -1))], 3, NONE)
    b.face([(0, -1, -1), (1, -1, -1), (1, -1, g(1, -1)), (0, -1, 0)], 3, NONE)
    b.face([(0, 1, -1), (1, 1, -1), (1, 1, g(1, 1)), (0, 1, 0)], 3, NONE)
    m = b.finish("c", 4)
    m.warped = [2, 3]  # the surface z = w x y
    e0, e1 = b.verts[b.vid((0, -1, 0))], b.verts[b.vid((0, 1, 0))]
    # A -> C and C -> A (diagonal), D -> B and B -> D
    m.edges = [dict(a=e0, b=e1, dirs=[(-1, 0, -1), (1, 0, 1), (-1, 0, 1), (1, 0, -1)])]
    return m


def geom_d(w, off):
    """(d) cell B is entered through the flat face G1 (from the all-planar box A); its own warped face W (x = w y z)
    meets G1 along the edge (0,-1,0)-(0,1,0), so W is crossed just behind or just after the crossing of G1."""
    b = Builder(off)
    b.ref = {0: (0, 0, -0.5), 1: (-0.5, 0, 0.5), 2: (0.5, 0, 0.5)}  # A B C
    b.face([(-1, -1, -1), (1, -1, -1), (1, 1, -1), (-1, 1, -1)], 0, NONE)
    b.face([(-1, -1, -1), (-1, 1, -1), (-1, 1, 0), (-1, -1, 0)], 0, NONE)
    b.face([(1, -1, -1), (1, 1, -1), (1, 1, 0), (1, -1, 0)], 0, NONE)
    b.face([(-1, -1, -1), (1, -1, -1), (1, -1, 0), (0, -1, 0), (-1, -1, 0)], 0, NONE)
    b.face([(-1, 1, -1), (1, 1, -1), (1, 1, 0), (0, 1, 0), (-1, 1, 0)], 0, NONE)
    b.face([(-1, -1, 0), (0, -1, 0), (0, 1, 0), (-1, 1, 0)], 0, 1)  # G1
    b.face([(0, -1, 0), (1, -1, 0), (1, 1, 0), (0, 1, 0)], 0, 2)  # G2
    W = [(0, -1, 0), (0, 1, 0), (w, 1, 1), (-w, -1, 1)]
    b.face(W, 1, 2)
    b.face([(-1, -1, 1), (-w, -1, 1), (w, 1, 1), (-1, 1, 1)], 1, NONE)
    b.face([(-1, -1, 0), (-1, 1, 0), (-1, 1, 1), (-1, -1, 1)], 1, NONE)
    b.face([(-1, -1, 0), (0, -1, 0), (-w, -1, 1), (-1, -1, 1)], 1, NONE)
    b.face([(-1, 1, 0), (0, 1, 0), (w, 1, 1), (-1, 1, 1)], 1, NONE)
    b.face([(-w, -1, 1), (1, -1, 1), (1, 1, 1), (w, 1, 1)], 2, NONE)
    b.face([(1, -1, 0), (1, 1, 0), (1, 1, 1), (1, -1, 1)], 2, NONE)
    b.face([(0, -1, 0), (1, -1, 0), (1, -1, 1), (-w, -1, 1)], 2, NONE)
    b.face([(0, 1, 0), (1, 1, 0), (1, 1, 1), (w, 1, 1)], 2, NONE)
    m = b.finish("d", 3)
    m.warped = [7]  # W
    e0, e1 = b.verts[b.vid((0, -1, 0))], b.verts[b.vid((0, 1, 0))]
    # from A (below) up into B (x<0) or C (x>0), and back down
    m.edges = [dict(a=e0, b=e1, dirs=[(-0.3, 0, 1), (0.3, 0, 1), (-1, 0, 1), (1, 0, 1), (0.3, 0, -1), (-0.3, 0, -1), (1, 0, -1), (-1, 0, -1)])]
    return m


def geom_e(h, off):
    """(e) W6-16: (a) with WARPED BOUNDARY faces too (saddle bottom and top; the side walls stay planar), so the hull is
    not convex: a line can leave the mesh and come back (the reference stops at the first exit, as a vacuum ray does)."""
    b = Builder(off)
    b.ref = {0: (0, 0, -0.5), 1: (0, 0, 1.0)}
    xy = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
    s = [h, -h, h, -h]
    W = [(x, y, z) for (x, y), z in zip(xy, s)]
    lo = [(x, y, -1 + z) for (x, y), z in zip(xy, s)]
    hi = [(x, y, 2 - z) for (x, y), z in zip(xy, s)]
    b.face(W, 0, 1)
    b.face(lo, 0, NONE)
    b.face(hi, 1, NONE)
    for k in range(4):
        j = (k + 1) % 4
        b.face([lo[k], lo[j], W[j], W[k]], 0, NONE)
        b.face([W[k], W[j], hi[j], hi[k]], 1, NONE)
    m = b.finish("e", 2)
    m.edges = []
    m.warped = [0, 1, 2]
    return m


def geom_f(w, off, n=3, seed=2):
    """(f) W6-16 (the reviewer's grid): n^3 hexes on [0,2]^3, every vertex jittered by at most w per coordinate (on a
    2^-10 grid), boundary vertices included: every face warped, the hull NOT convex at faces, edges and vertices."""
    r = random.Random(seed)
    b = Builder(off)
    P = {}
    for i in range(n + 1):
        for j in range(n + 1):
            for k in range(n + 1):
                P[i, j, k] = tuple(2.0 * x / n + round(r.uniform(-w, w) * 1024) / 1024 for x in (i, j, k))
    cid = lambda i, j, k: (i * n + j) * n + k
    for i in range(n):
        for j in range(n):
            for k in range(n):
                pts = [P[i + x, j + y, k + z] for x in (0, 1) for y in (0, 1) for z in (0, 1)]
                b.ref[cid(i, j, k)] = tuple(sum(p[a] for p in pts) / 8 for a in range(3))
    for ax in range(3):
        for i in range(n + 1):
            for j in range(n):
                for k in range(n):
                    def v(j2, k2):
                        t = [0, 0, 0]
                        t[ax], t[(ax + 1) % 3], t[(ax + 2) % 3] = i, j2, k2
                        return P[tuple(t)]

                    def c(i2):
                        t = [0, 0, 0]
                        t[ax], t[(ax + 1) % 3], t[(ax + 2) % 3] = i2, j, k
                        return cid(*t)

                    ring = [v(j, k), v(j + 1, k), v(j + 1, k + 1), v(j, k + 1)]
                    if i == 0:
                        b.face(ring, c(0), NONE)
                    elif i == n:
                        b.face(ring, c(n - 1), NONE)
                    else:
                        b.face(ring, c(i - 1), c(i))
    m = b.finish("f", n ** 3)
    m.edges = []
    m.warped = [f.ix for f in m.faces if not f.planar]
    return m


GEOMS = {"a": geom_a, "b": geom_b, "c": geom_c, "d": geom_d, "e": geom_e, "f": geom_f}


def build(name, warp, offname):
    return GEOMS[name](warp, OFFSETS[offname])
