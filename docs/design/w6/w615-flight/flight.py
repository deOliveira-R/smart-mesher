"""W6-15 PROTOA: the FLIGHT-LINE rule of docs/design/w6/w614-track.md (ruling F27 item 3b), in the readings that were run.

  flight1   the rule AS WRITTEN: flight line inherited, crossing list of ALL faces of the cell on the line, clusters by
            the gap rule (tie_width), the net of a cluster decides, consumed cluster = everything at s <= flight_s;
            validity needs entered_via to be a face of the cell; a cell whose faces are all planar runs today's code.
  flight1r  flight1 with the validity rule relaxed for a line held in the cell of a located start (no entered_via).
  flight2   the repaired rule (docs/design/w6/w615-flight.md section 6): the same line, positions and validity rules, but
            the crossings of the cell are an EXACT TOTAL ORDER of events (exact parameter, equal parameters ordered by
            the symbolically perturbed surface); the cell entered through event e leaves at the first event after e; no
            cluster, no net, no tie_width in the decision; a located start whose cell does not hold the line is
            relocated by the exact parity of the events behind the start. A cell with only planar faces runs today's code.
  flight2x  flight2 with the line held and the events used in EVERY cell of a mesh that has a non-planar face.

FLOAT (as the tracker would hold it): flight_o, flight_dir, flight_t (f64), pos = fl(o + t u), u = o2 - o, |u|, the
track length (t2 - t1)|u|, tie_width, the validity test. EXACT: edge signs (as today), and for the flight rule also the
crossing parameter of every crossed triangle as a rational and the order of events (the extra exactness).
"""
from core import *
from today import St, Lost, exit_convex, exit_generic, tri_t_float
import today
from lines import near_cells, closest_on_triangle


def line_of(st, o, d):
    L = getattr(st, "_line", None)
    if L is not None and L.o == tuple(o) and L.d == tuple(d):
        return L
    L = Line(o, d)
    st._line = L
    return L


def pos_at(line, t):
    """pos = fl(o_f + t u): the only way a position is written while a line is held (never chained)."""
    u = line.uf
    return (line.o[0] + t * u[0], line.o[1] + t * u[1], line.o[2] + t * u[2])


def valid(M, st, relax):
    """The validity rule, an equality: flight_valid == 1, finite, dir bit-identical, entered_via a face of the cell,
    pos bit-identical to fl(o_f + flight_t u)."""
    if st.fv != 1 or st.fo is None:
        return False
    vals = list(st.fo) + list(st.fdir) + [st.ft]
    if not all(math.isfinite(x) for x in vals):
        return False
    if tuple(st.dir) != tuple(st.fdir):
        return False
    if st.entry == NONE:
        if not relax:   # as written: entered_via must be a face of the cell (a located start has none)
            return False
    elif st.cell == NONE or st.entry not in M.cell_faces[st.cell]:
        return False
    line = line_of(st, st.fo, st.fdir)
    return tuple(st.pos) == pos_at(line, st.ft)


def entered(M, st):
    """W6-16: a held line is only usable in the cell its consumed event ENTERS (or, with none consumed, the cell that holds
    the line at its origin). Without it a caller that writes another cell and leaves `pos` bit for bit (a delta jump
    shorter than an ulp onto a face, then `locate` naming the other side) makes the walk look for the exit of a cell it
    never entered: `lost:NoExit`, 41 of 14,350 jumps of the full extra run."""
    if st.cell == NONE:
        return True
    line = line_of(st, st.fo, st.fdir)
    line.sos = True
    if st.etri is None:
        return inside_v2(M, line, st.cell)
    return st.etri[0] == st.entry and any((e.f, e.j) == st.etri and not e.out for e in events_of(M, line, st.cell))


class Ev:
    __slots__ = ("s", "f", "j", "out")

    def __init__(self, s, f, j, out):
        self.s, self.f, self.j, self.out = s, f, j, out


def events_of(M, line, c):
    """All crossings of the faces of cell c on the line (exact predicates, exact parameters), in the exact total order:
    by parameter, equal parameters by the parameter on the symbolically perturbed surface."""
    key = ("ev", c)
    r = line.cache.get(key)
    if r is not None:
        return r
    ev = []
    for f in M.cell_faces[c]:
        fa = M.faces[f]
        s_pos = fa.left == c
        for j, along in M.crossings(line, f):
            k = ("s", f, j)
            s = line.cache.get(k)
            if s is None:
                s = line.cache[k] = M.tri_s(line, f, j)
            ev.append(Ev(s, f, j, along == s_pos))
    ev.sort(key=lambda e: e.s)
    i = 0
    while i < len(ev):
        k = i
        while k + 1 < len(ev) and ev[k + 1].s == ev[i].s:
            k += 1
        if k > i:
            def eps_key(e):
                kk = ("e", e.f, e.j)
                v = line.cache.get(kk)
                if v is None:
                    v = line.cache[kk] = M.tri_s_eps(line, e.f, e.j)
                return v
            ev[i:k + 1] = sorted(ev[i:k + 1], key=eps_key)
        i = k + 1
    line.cache[key] = ev
    return ev


def clusters(members, o):
    cl = []
    for e in members:
        if cl and e.s - cl[-1][-1].s <= Fr(tie_width(o, float(e.s))):
            cl[-1].append(e)
        else:
            cl.append([e])
    return cl


def net_of(k):
    return sum(1 if e.out else -1 for e in k)


# ---- the decision, two readings ----------------------------------------------------------------------------------

def decide_v1(M, st, line, c, fresh):
    """Returns ('zero', face, j, cluster_end) for a zero-length crossing at a located start, or
    ('exit', s, face, j, cluster_end). Crossing list of ALL faces of c, clusters across faces, net > 0 exits."""
    ev = events_of(M, line, c)
    if fresh:
        cl = clusters(ev, line.o)
        tw0 = tie_width(line.o, 0.0)
        k0 = None
        for k in cl:
            if any(-TOL <= float(e.s) <= tw0 for e in k):
                k0 = k
                break
        if k0 is not None:
            fs = k0[-1].s
            if net_of(k0) > 0:
                fo = next(e for e in k0 if e.out)
                return ("zero", fo.f, fo.j, fs)
        else:
            fs = Fr(-TOL)
    else:
        fs = st.fs
    members = [e for e in ev if e.s > fs]
    for k in clusters(members, line.o):
        if net_of(k) > 0:
            fo = next(e for e in k if e.out)
            return ("exit", k[0].s, fo.f, fo.j, k[-1].s, fs)
    raise Lost("NoExit")


def decide_v2(M, st, line, c, fresh):
    """Exact event walk. Returns like decide_v1 (cluster_end is the exit event's own parameter)."""
    ev = events_of(M, line, c)
    if fresh:
        # events behind the start: parameter < 0, or = 0 and on the negative side of the perturbation
        behind = []
        for e in ev:
            if e.s < 0 or (e.s == 0 and M.tri_s_eps(line, e.f, e.j) < 0):
                behind.append(e)
        nb = len(behind)
        net = sum(1 if not e.out else -1 for e in behind)  # entering minus outward
        if net == 1:
            pos_i = nb
        elif net == 0:
            if behind:
                e = behind[-1]
                if not e.out:
                    raise Lost("Parity")
                return ("zero", e.f, e.j, e.s)
            # the line is outside c at the start and c has no event behind: the located cell is not the cell of the
            # line. Candidates: the cells across the faces of c within tol of the start (tol only enumerates; the
            # choice is by the exact events of the candidate: inside means entering minus outward behind = 1).
            for n2 in near_cells(M, line.o, TOL):  # the cells `locate` may return for this point (cell BVH, tol)
                if n2 != c and inside_v2(M, line, n2):
                    return ("relocate", NONE, n2)
            raise Lost("NoCell")
        else:
            raise Lost("Parity")
    else:
        if st.etri is None:
            pos_i = 0
            while pos_i < len(ev) and (ev[pos_i].s < 0 or (ev[pos_i].s == 0 and M.tri_s_eps(line, ev[pos_i].f, ev[pos_i].j) < 0)):
                pos_i += 1
        else:
            ids = [i for i, e in enumerate(ev) if (e.f, e.j) == st.etri]
            if not ids:
                raise Lost("EntryEventMissing")
            pos_i = ids[0] + 1
    if pos_i >= len(ev):
        raise Lost("NoExit")
    e = ev[pos_i]
    if not e.out:
        raise Lost("Sense")
    return ("exit", e.s, e.f, e.j, e.s, None)


def total_order(M, line, ev):
    """Sort events by exact parameter, equal parameters by the parameter on the perturbed surface."""
    ev.sort(key=lambda e: e.s)
    i = 0
    while i < len(ev):
        k = i
        while k + 1 < len(ev) and ev[k + 1].s == ev[i].s:
            k += 1
        if k > i:
            ev[i:k + 1] = sorted(ev[i:k + 1], key=lambda e: M.tri_s_eps(line, e.f, e.j))
        i = k + 1
    return ev


def behind_start(M, line, e):
    """The event is behind the origin of the line (on the perturbed surface when its parameter is exactly 0)."""
    return e.s < 0 or (e.s == 0 and M.tri_s_eps(line, e.f, e.j) < 0)


# ---- W6-16: the outside as one more cell -------------------------------------------------------------------------

def boundary_events(M, line):
    """The events of the OUTSIDE on the line: the crossings of the boundary faces (right == NONE). `out` keeps the
    mesh's sense (True = the line leaves the mesh). The same (f, j, s) as in the list of the face's left cell."""
    r = line.cache.get("bnd")
    if r is None:
        ev = []
        for fa in M.faces:
            if fa.right != NONE:
                continue
            for j, along in M.crossings(line, fa.ix):
                ev.append(Ev(M.tri_s(line, fa.ix, j), fa.ix, j, along))
        r = line.cache["bnd"] = total_order(M, line, ev)
    return r


def enter_ahead(M, line):
    """The line is in no candidate cell at its origin: it is outside. The first boundary event ahead enters the mesh,
    or there is none and the ray ends at once."""
    ev = boundary_events(M, line)
    behind = [e for e in ev if behind_start(M, line, e)]
    if sum(1 if not e.out else -1 for e in behind) != 0:
        raise Lost("Candidates")  # the line IS inside the mesh, in a cell the candidates missed
    for e in ev:
        if not behind_start(M, line, e):
            if e.out:
                raise Lost("Sense")
            return ("enter", e.s, e.f, e.j)
    last = NONE
    for e in behind:
        if e.out:
            last = e.f
    return ("miss", last)


def leaving_face(M, line, last):
    """The boundary face a ray that has no length in the mesh leaves through at its origin (only for the caller's boundary
    action, e.g. the mirror: no chord and no cell depends on it). Candidates: the boundary faces within `tol` of the
    origin (`tol` = tol.linear, as `locate` uses it). Among them: `last`, the face of the last exit behind the origin;
    else (the perturbed line passes outside a hull edge and crosses neither face) the face whose plane normal n has the
    largest d.n > 0, lowest id on a tie; else none."""
    near = []
    for fa in M.faces:
        if fa.right == NONE and any(norm3(sub3(line.o, closest_on_triangle(line.o, *t.pts))) <= TOL for t in fa.tris):
            near.append(fa.ix)
    if last in near and dot3(M.faces[last].nrm, line.d) > 0:
        return last
    out = [(-dot3(M.faces[f].nrm, line.d), f) for f in near if dot3(M.faces[f].nrm, line.d) > 0]
    return min(out)[1] if out else NONE


def decide_b(M, st, line, c, fresh):
    """flight2x with the boundary of the mesh (W6-16). Inside cells it is decide_v2. A fresh line is in the cell the
    state names, else in one of the cells near the point, else outside; it never walks through events behind its start."""
    if not fresh:
        return decide_v2(M, st, line, c, False) if c != NONE else enter_ahead(M, line)
    if c != NONE:
        behind = [e for e in events_of(M, line, c) if behind_start(M, line, e)]
        net = sum(1 if not e.out else -1 for e in behind)
        if net == 1:
            return decide_v2(M, st, line, c, True)
        if net != 0:
            raise Lost("Parity")
    for n2 in near_cells(M, line.o, TOL):
        if n2 != c and inside_v2(M, line, n2):
            return ("relocate", NONE, n2)
    return enter_ahead(M, line)


def inside_v2(M, line, c):
    """Is the line inside cell c at its start point (parameter 0, ties by the perturbation)? Exact."""
    net = 0
    for e in events_of(M, line, c):
        if e.s < 0 or (e.s == 0 and M.tri_s_eps(line, e.f, e.j) < 0):
            net += 1 if not e.out else -1
    return net == 1


def step_flight(M, st, max_dist, mode, relax, allc=False, bnd=False, force=False):
    c, d = st.cell, st.dir
    if allc and not M.any_nonplanar and not force:  # a mesh with only planar faces never runs the rule: today's tracker, bit for bit
        return today.step_today(M, st, max_dist)
    if not allc and not M.nonplanar_cell[c]:
        return planar_cell_step(M, st, max_dist, mode)
    fresh = not valid(M, st, relax) or (bnd and not entered(M, st))
    if fresh:
        st.fv = 0
        line = line_of(st, st.pos, d)
        st.ft = 0.0
        st.fs, st.etri = None, None
    else:
        line = line_of(st, st.fo, st.fdir)
    line.sos = bnd
    if bnd:
        dec = decide_b(M, st, line, c, fresh)
    elif mode == 3:
        # ablation: the clusters and nets of flight1 for the decision, the exact start (parity, relocation) of flight2
        dec = None
        if fresh:
            try:
                d2 = decide_v2(M, st, line, c, True)
                if d2[0] in ("zero", "relocate"):
                    dec = d2
            except Lost:
                pass
        if dec is None:
            dec = decide_v1(M, st, line, c, fresh)
    else:
        dec = (decide_v1 if mode == 1 else decide_v2)(M, st, line, c, fresh)
    kind = dec[0]
    if kind == "miss":  # nothing of the mesh ahead: a boundary step of length 0 through the face the ray leaves at pos
        # the face reported is that face or NONE, never what `entered_via` held before (after a mirror: the face just
        # mirrored on, which the caller would mirror on again)
        st.entry = leaving_face(M, line, dec[1]) if c != NONE else NONE
        st.etri = None
        st.fv = 0
        return 0.0, "boundary"
    if kind == "enter":
        _, s, f, j = dec
        t = max(float(s), st.ft)
        length = (t - st.ft) * line.un
        if length > max_dist:
            st.ft = st.ft + max_dist / line.un
            st.pos = pos_at(line, st.ft)
            st.fv, st.fo, st.fdir = 1, line.o, tuple(d)
            st.cell, st.entry, st.etri = NONE, NONE, None
            return max_dist, "limit_out"
        st.cell, st.entry = M.faces[f].left, f
        set_flight(M, st, line, t, f, j, s, allc)
        return length, "enter"
    if kind == "relocate":
        _, f, n2 = dec
        st.cell, st.entry, st.fv = n2, f, 0   # a zero-length step; the next step decides afresh in the cell found
        st.pos = pos_at(line, 0.0)
        return 0.0, "face"
    if kind == "zero":
        _, f, j, s_end = dec
        other = M.other(f, c)
        st.entry = f
        st.cell = other
        if other == NONE:
            st.pos = pos_at(line, 0.0)
            return 0.0, "boundary"
        set_flight(M, st, line, 0.0, f, j, s_end, allc)
        return 0.0, "face"
    _, s_exit, f, j, s_end, _fs = dec
    t_exit = max(float(s_exit), st.ft)
    length = (t_exit - st.ft) * line.un
    if length > max_dist:
        tp = st.ft + max_dist / line.un
        st.pos = pos_at(line, tp)
        st.ft = tp
        st.fv, st.fo, st.fdir = 1, line.o, tuple(d)
        if fresh:
            st.fs = _fs if mode in (1, 3) else Fr(0)
            st.etri = None
        return max_dist, "limit"
    other = M.other(f, c)
    st.pos = pos_at(line, t_exit)
    st.entry = f
    st.cell = other
    if other == NONE:
        st.fv = 0
        return length, "boundary"
    set_flight(M, st, line, t_exit, f, j, s_end, allc)
    return length, "face"


def set_flight(M, st, line, t, f, j, s_end, allc=False):
    if M.nonplanar_cell[st.cell] or allc:
        st.fv, st.fo, st.fdir, st.ft = 1, line.o, tuple(st.dir), t
        st.fs, st.etri = s_end, (f, j)
        st.pos = pos_at(line, t)
        st._line = line
    else:
        st.fv = 0


def planar_cell_step(M, st, max_dist, mode):
    """A cell whose faces are all planar runs today's code on the rebuilt line (and never reads a flight line). When the
    cell entered has a non-planar face, the line of this step is the new flight line (section 3 of w614-track.md)."""
    o, d, c = st.pos, st.dir, st.cell
    st.fv = 0
    if M.convex[c]:
        t, f = exit_convex(M, c, o, d, st.entry)
    else:
        t, f = exit_generic(M, c, o, d, st.entry)
    if t > max_dist:
        st.pos = madd3(o, d, max_dist)
        return max_dist, "limit"
    other = M.other(f, c)
    if other == NONE or not M.nonplanar_cell[other]:
        st.pos = madd3(o, d, t)
        st.entry = f
        if other != NONE:
            st.cell = other
        return t, ("boundary" if other == NONE else "face")
    line = Line(o, d)
    cr = M.crossings(line, f)
    if not cr:  # the float decision of a planar cell and the exact predicates disagree: no line can be carried
        st.pos = madd3(o, d, t)
        st.entry = f
        st.cell = other
        return t, "face"
    best = None
    for j, _ in cr:
        s = M.tri_s(line, f, j)
        if best is None or abs(float(s) * line.un - t) < best[0]:
            best = (abs(float(s) * line.un - t), j, s)
    _, j, s = best
    t_exit = float(s)
    st.cell, st.entry = other, f
    st.dir = tuple(d)
    set_flight_new(M, st, line, t_exit, f, j, s, mode)
    return t_exit * line.un, "face"


def set_flight_new(M, st, line, t, f, j, s, mode):
    """Start a flight line on the entry of a non-planar cell from a planar one: consumed = the entered event (v2) or the
    merged cluster of the cell entered that holds it (v1)."""
    st.fv, st.fo, st.fdir, st.ft = 1, line.o, tuple(st.dir), t
    st._line = line
    st.etri = (f, j)
    if mode in (1, 3):
        ev = events_of(M, line, st.cell)
        end = s
        for k in clusters(ev, line.o):
            if any((e.f, e.j) == (f, j) for e in k):
                end = k[-1].s
        st.fs = end
    else:
        st.fs = s
    st.pos = pos_at(line, t)


RULES = {
    "flight1": lambda M, st, md: step_flight(M, st, md, 1, False),
    "flight1r": lambda M, st, md: step_flight(M, st, md, 1, True),
    "flight1rl": lambda M, st, md: step_flight(M, st, md, 3, True),
    "flight2": lambda M, st, md: step_flight(M, st, md, 2, True),
    "flight2x_w615": lambda M, st, md: step_flight(M, st, md, 2, True, True),  # the rule of W6-15, no boundary case
    "flight2x": lambda M, st, md: step_flight(M, st, md, 2, True, True, True),
    # not a rule of the proposal: flight2x run on an all-planar mesh too (the warp-0 control of the RULE; the tracker would not)
    "flight2x_forced": lambda M, st, md: step_flight(M, st, md, 2, True, True, True, True),
}
