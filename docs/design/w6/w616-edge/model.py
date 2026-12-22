"""W6-16 EDGE: today's `exit_convex` (the copy of ../w615-flight/today.py) on the tet meshes dumped by edge.rs, and an
exact-rational reference for the same line p0 + t d (the floats the tracker was given)."""
import json
import os
import sys
from fractions import Fraction as Fr

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "w615-flight"))
import core  # noqa: E402
import today  # noqa: E402


def mesh_from(verts, faces, nc):
    M = core.Mesh("kuhn", verts, faces, nc)
    # the plane of a face exactly as `Core::derive` computes it (area vector about the vertex mean)
    for f in M.faces:
        pts = [verts[v] for v in f.ring]
        s = (0.0, 0.0, 0.0)
        for p in pts:
            s = core.add3(s, p)
        apex = core.mul3(s, 1.0 / len(pts))
        a = (0.0, 0.0, 0.0)
        for i in range(len(pts)):
            a = core.add3(a, core.mul3(core.cross3(core.sub3(pts[i], apex), core.sub3(pts[(i + 1) % len(pts)], apex)), 0.5))
        f.nrm = core.mul3(a, 1.0 / core.norm3(a))
        f.d = core.dot3(f.nrm, apex)
    assert all(M.convex), "a tetrahedron is not on the Cyrus-Beck path"
    M.exact_planes = {}
    return M


def load(path):
    with open(path) as fh:
        head = json.loads(fh.readline())
        lines = [json.loads(s) for s in fh]
    M = mesh_from([tuple(p) for p in head["verts"]], [(f[0], f[1], f[2]) for f in head["faces"]], head["cells"])
    today.TOL = head["tol"]
    M.scale = head["scale"]
    M.mag = head.get("mag", M.scale)
    return M, lines


def walk(M, cell, p0, d, cap=2000):
    """Today's walk with recovery off. Returns (end, steps) with steps = (cell, t, face, pos before the step)."""
    st = today.St(cell, p0, d)
    steps = []
    if cell < 0:
        return "Lost:NoStartCell", steps
    for _ in range(cap):
        o, c = st.pos, st.cell
        try:
            t, f = today.exit_convex(M, c, o, st.dir, st.entry)
        except today.Lost as e:
            return "Lost:" + e.why, steps
        steps.append((c, t, f, o))
        st.pos = core.madd3(o, st.dir, t)
        st.entry = f
        other = M.other(f, c)
        if other == core.NONE:
            return "Exit", steps
        st.cell = other
    return "Lost:Cap", steps


def planes(M, c):
    """(outward normal, offset, face) of the four faces of tetrahedron c, exact from the vertices."""
    r = M.exact_planes.get(c)
    if r is None:
        vs = sorted({v for f in M.cell_faces[c] for v in M.faces[f].ring})
        P = {v: core.frs(M.verts[v]) for v in vs}
        r = []
        for f in M.cell_faces[c]:
            a, b, cc = (P[v] for v in M.faces[f].ring)
            n = core.cross3(core.sub3(b, a), core.sub3(cc, a))
            opp = P[next(v for v in vs if v not in M.faces[f].ring)]
            if core.dot3(n, core.sub3(opp, a)) > 0:
                n = (-n[0], -n[1], -n[2])
            r.append((n, core.dot3(n, a), f))
        M.exact_planes[c] = r
    return r


class Exact:
    """Parameter interval of the line p0 + t d in every tetrahedron, in rationals."""

    def __init__(self, M, p0, d):
        self.M = M
        self.p = core.frs(p0)
        self.d = core.frs(d)
        self.cache = {}

    def interval(self, c):
        """(t_in, t_out) with t_in <= t_out, or None when the line misses the closed tetrahedron."""
        if c in self.cache:
            return self.cache[c]
        lo = hi = None
        miss = False
        for n, off, _f in planes(self.M, c):
            nd = core.dot3(n, self.d)
            slack = off - core.dot3(n, self.p)
            if nd == 0:
                if slack < 0:
                    miss = True
                    break
            else:
                t = slack / nd
                if nd > 0:
                    hi = t if hi is None or t < hi else hi
                else:
                    lo = t if lo is None or t > lo else lo
        r = None if miss or lo > hi else (lo, hi)
        self.cache[c] = r
        return r


def violation(M, c, x):
    """Distance of the float point x outside tetrahedron c (largest over its face planes; negative: inside)."""
    worst = None
    px = core.frs(x)
    for n, off, _f in planes(M, c):
        ln = core.norm3(tuple(float(k) for k in n))
        v = float(core.dot3(n, px) - off) / ln
        worst = v if worst is None or v > worst else worst
    return worst


def edges_of(M):
    e = set()
    for f in M.faces:
        n = len(f.ring)
        for i in range(n):
            a, b = f.ring[i], f.ring[(i + 1) % n]
            e.add((min(a, b), max(a, b)))
    return sorted(e)


def seg_dist(p, a, b):
    ab = core.sub3(b, a)
    t = max(0.0, min(1.0, core.dot3(core.sub3(p, a), ab) / core.dot3(ab, ab)))
    return core.norm3(core.sub3(p, core.madd3(a, ab, t)))


def edge_dist(M, E, p):
    return min(seg_dist(p, M.verts[a], M.verts[b]) for a, b in E)
