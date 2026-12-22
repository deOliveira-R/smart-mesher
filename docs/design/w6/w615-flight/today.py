"""W6-15 PROTOA: TODAY's rule (crates/sm-rt/src/walk.rs and tracker.rs `step_once`, line by line, in floats).

The line is rebuilt in every step: o = pos, o2 = fl(o + dir); the crossing set of a face is exact (edge signs,
SoS); the crossing PARAMETER is the tracker's float expression `tri_t`; the entry face is dropped when the crossing
is entering or the face is grazed against its MEAN plane (`graze`); `decide_exit` is copied; pos = madd(o, d, t).
"""
from core import *


class St:
    """TrackState as the tracker holds it, plus the flight line fields of the proposal (unused by today's rule)."""

    def __init__(self, cell, pos, dir, entry=NONE):
        self.cell, self.pos, self.dir, self.entry = cell, tuple(pos), tuple(dir), entry
        self.fv = 0          # flight_valid
        self.fo = None       # flight_o
        self.fdir = None     # flight_dir
        self.fs = None       # flight_s (v1: end of the consumed cluster; v2: key of the consumed event)
        self.ft = 0.0        # flight_t (parameter of pos on the line)
        self.etri = None     # entered triangle (v2)

    def copy(self):
        s = St(self.cell, self.pos, self.dir, self.entry)
        s.fv, s.fo, s.fdir, s.fs, s.ft, s.etri = self.fv, self.fo, self.fdir, self.fs, self.ft, self.etri
        return s


class Lost(Exception):
    def __init__(self, why):
        self.why = why


def tri_t_float(face, j, o, d):
    """The tracker's float parameter of fan triangle j of `face` (distance along the unit dir)."""
    if face.planar:
        nd = dot3(face.nrm, d)
        return 0.0 if nd == 0.0 else (face.d - dot3(face.nrm, o)) / nd
    p0, p1, p2 = face.tris[j].pts
    nt = cross3(sub3(p1, p0), sub3(p2, p0))
    nd = dot3(nt, d)
    if nd == 0.0:
        c = mul3(add3(add3(p0, p1), p2), 1.0 / 3.0)
        return dot3(sub3(c, o), d)
    return dot3(nt, sub3(p0, o)) / nd


def exit_convex(M, c, o, d, entry):
    faces = M.cell_faces[c]
    tmin = math.inf
    for f in faces:
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        md = s * dot3(fa.nrm, d)
        slack = s * (fa.d - dot3(fa.nrm, o))
        if slack < -TOL:
            raise Lost("Outside")
        if md <= 0.0 or (md <= GRAZE_COS and (f == entry or slack <= TOL)):
            continue
        t = max(slack / md, 0.0)
        if t < tmin:
            tmin = t
    if not math.isfinite(tmin):
        raise Lost("NoExit")
    tie = tie_width(o, tmin)
    best = 1 << 60
    for f in faces:
        if f > best:
            continue
        fa = M.faces[f]
        s = 1.0 if fa.left == c else -1.0
        md = s * dot3(fa.nrm, d)
        if md <= 0.0:
            continue
        slack = s * (fa.d - dot3(fa.nrm, o))
        if md <= GRAZE_COS and (f == entry or slack <= TOL):
            continue
        if max(slack / md, 0.0) <= tmin + tie:
            best = f
    return tmin, best


def exit_generic(M, c, o, d, entry):
    line = Line(o, d)
    hits = []
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        s_pos = fa.left == c
        graze = f == entry and abs(dot3(fa.nrm, d)) <= GRAZE_COS
        for j, along in M.crossings(line, f):
            outward = along == s_pos
            if f == entry and (not outward or graze):
                continue
            hits.append((tri_t_float(fa, j, o, d), f << 1 | int(outward)))
    return decide_exit(hits, o)


def decide_exit(hits, o):
    usable = [h for h in hits if h[0] >= -TOL and (h[1] & 1 == 1 or h[0] > 4.0 * TOL)]
    if not usable:
        raise Lost("NoExit")
    t0, w0 = min(usable, key=lambda h: (h[0], h[1] >> 1))
    if w0 & 1 == 1:
        tie = tie_width(o, t0)
        bf, bt = 1 << 60, math.inf
        for t, w in hits:
            if w & 1 == 1 and t >= -TOL and t <= t0 + tie:
                bf = min(bf, w >> 1)
                bt = min(bt, t)
        return max(bt, 0.0), bf
    best = None
    for t, w in hits:
        if w & 1 == 1 and t >= -TOL and t <= t0 + 4.0 * TOL:
            f = w >> 1
            if best is None or t < best[0] or (t == best[0] and f < best[1]):
                best = (t, f)
    if best is None:
        raise Lost("Sense")
    return max(best[0], 0.0), best[1]


def complement_step(M, st, max_dist):
    """`complement_step` + `enter_from_outside` (W6-16, for starts outside): the nearest entering crossing of the
    boundary faces with t >= -tol; no entry ends the ray (the box exit of the real tracker is not modelled)."""
    o, d = st.pos, st.dir
    line = Line(o, d)
    best = None
    for fa in M.faces:
        if fa.right != NONE:
            continue
        for j, along in M.crossings(line, fa.ix):
            t = tri_t_float(fa, j, o, d)
            if along or t < -TOL:
                continue
            if best is None or (t, fa.ix) < best:
                best = (t, fa.ix)
    if best is None:
        return 0.0, "boundary"
    t = max(best[0], 0.0)
    if t > max_dist:
        st.pos = madd3(o, d, max_dist)
        return max_dist, "limit_out"
    st.pos = madd3(o, d, t)
    st.cell, st.entry = M.faces[best[1]].left, best[1]
    return t, "enter"


def step_today(M, st, max_dist):
    """One step; returns (length, end) with end in 'limit', 'face', 'boundary'. Mutates st like step_once."""
    o, d, c = st.pos, st.dir, st.cell
    if c == NONE:
        return complement_step(M, st, max_dist)
    if M.convex[c]:
        t, f = exit_convex(M, c, o, d, st.entry)
    else:
        t, f = exit_generic(M, c, o, d, st.entry)
    if t > max_dist:
        st.pos = madd3(o, d, max_dist)
        return max_dist, "limit"
    other = M.other(f, c)
    st.pos = madd3(o, d, t)
    st.entry = f
    if other == NONE:
        return t, "boundary"
    st.cell = other
    return t, "face"
