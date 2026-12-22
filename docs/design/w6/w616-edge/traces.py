"""W6-16 EDGE: two traces quoted in w616-edge.md, on the dumps of edge.rs.
  python3 traces.py skips DUMP_KUHN0.jsonl   every grazing face skipped on the "not the exact exit" lines (section 4)
  python3 traces.py repro DUMP_GRAZE.jsonl   the reproducer of section 5c, step by step, in rationals
  python3 traces.py starts ROWS.txt DUMP_DIR  the faces of the two start reproducers of section 3 (both jitters)
"""
import collections
import sys

import classify as C
from model import Exact, load, planes, walk
import core
import today


def setup(path):
    C.M, C.LINES = load(path)
    C.set_box()
    C.BOXES = C.boxes(C.M)
    C.GRID = C.grid_of(C.BOXES)
    return C.M


def face_at(M, E, c, f, o):
    """(float n.d, float slack, exact n.d, exact slack at p0) of face f seen from cell c."""
    fa = M.faces[f]
    s = 1.0 if fa.left == c else -1.0
    n, off, _ = next(x for x in planes(M, c) if x[2] == f)
    return s * core.dot3(fa.nrm, tuple(float(x) for x in E.d)), s * (fa.d - core.dot3(fa.nrm, o)), core.dot3(n, E.d), off - core.dot3(n, E.p)


def skips(M):
    tot, lines = collections.Counter(), 0
    for i, ln in enumerate(C.LINES):
        if ln["fate"] != "Ok":
            continue
        r = C.judge(i)
        if "not the exact exit" not in r.get("cause", ""):
            continue
        lines += 1
        p0, d = tuple(ln["p0"]), tuple(ln["d"])
        E = Exact(M, p0, d)
        _end, st = walk(M, ln["cell"], p0, d)
        k = r["step"] - 1
        c, _t, _f, o = st[k]
        entry = st[k - 1][2] if k else core.NONE
        ex = C.exact_exit(E, c)
        for g in M.cell_faces[c]:
            md, sl, nd, sl0 = face_at(M, E, c, g, o)
            if 0.0 < md <= today.GRAZE_COS and (g == entry or sl <= today.TOL):
                sign = "exact n.d > 0" if nd > 0 else "exact n.d < 0" if nd < 0 else "exact n.d = 0"
                where = "p0 in the plane" if sl0 == 0 else "p0 off the plane"
                tot[(sign, where, "IS the exact exit" if g in ex else "not the exact exit")] += 1
                print(f"line {i} step {k} cell {c} face {g} float n.d {md!r} slack {sl!r} exact n.d {float(nd)!r} {sign}, {where}, exact exit faces {ex}")
    print(f"lines {lines}, skipped faces {sum(tot.values())}: {dict(tot)}")


def repro(M):
    p0 = (-0.788357121186773, 0.8880806993638567, 0.7391380841330045)
    d = (0.9516179671682519, 0.3058466521646662, 0.02968282200582976)
    E = Exact(M, p0, d)
    end, st = walk(M, 617, p0, d)
    T = 0.0
    for c, t, f, o in st:
        iv = E.interval(c)
        print(f"step cell {c} from T {T!r} length {t!r} face taken {f} exact interval {None if iv is None else [float(x) for x in iv]} exact exit {C.exact_exit(E, c)}")
        if c == 623:
            for g in M.cell_faces[c]:
                md, sl, nd, _ = face_at(M, E, c, g, o)
                print(f"   face {g} float n.d {md!r} float slack {sl!r} exact n.d {float(nd)!r}")
        T += t
    print(end)


def line4409(M):
    """The second review's line K 4409 (dumped by `w616_review_lines`): today's walk and the walk under "skip only if
    entry or slack <= 0", with every grazing face of each step."""
    ln = next(x for x in C.LINES if x["kind"].endswith("line 4409"))
    p0, d = tuple(ln["p0"]), tuple(ln["d"])
    E = Exact(M, p0, d)
    for name, run in (("today", lambda: walk(M, ln["cell"], p0, d)),
                      ("skip only if entry or slack <= 0", lambda: C.walk_variant("walk: skip a grazing face if entry, or slack <= 0", ln["cell"], p0, d))):
        end, st = run()
        T, entry = 0.0, core.NONE
        print(f"--- {name}: {end}")
        for c, t, f, o in st:
            iv = E.interval(c)
            print(f"step cell {c} from T {T!r} length {t!r} face taken {f} exact interval {None if iv is None else [float(x) for x in iv]} exact exit {C.exact_exit(E, c)}")
            for g in M.cell_faces[c]:
                md, sl, nd, sl0 = face_at(M, E, c, g, o)
                if 0.0 < md <= today.GRAZE_COS:
                    print(f"   face {g}{' (entry)' if g == entry else ''} float n.d {md!r} float slack {sl!r} exact n.d sign {(nd > 0) - (nd < 0)} exact crossing {None if nd == 0 else float(sl0 / nd)}")
            T, entry = T + t, f


def starts(rows, dumps):
    """For every `W616|repro|` sub-mesh: n.d and slack of each face of each of its cells at the start point, with the
    tracker's face planes (`model.py`) on the SUB-MESH (the table of section 3) and on the full 6x6x4 mesh, whose face
    rings differ, so that values at rounding size differ too. Corner k is that of the `corners` rows."""
    import json
    import re
    found, corners = [], {}
    for row in open(rows):
        m = re.match(r"W616\|repro\|jitter ([0-9.]+)\|([a-z ]+)\|tets \d+\|line (\d+) .*cells of the 6x6x4 mesh \[([0-9, ]+)\]", row)
        if m:
            found.append((m.group(1), m.group(2), int(m.group(3)), [int(x) for x in m.group(4).split(",")]))
        m = re.match(r"W616\|repro\|jitter ([0-9.]+)\|([a-z ]+)\|cell (\d+)\|corners (\[\[.*\]\])\|", row)
        if m:
            corners[m.group(1), m.group(2), int(m.group(3))] = [tuple(p) for p in json.loads(m.group(4))]
    assert len(found) == 4, found
    full = {}
    for jitter, cls, line, cells in found:
        if jitter not in full:
            M = setup(f"{dumps}/kuhn-{jitter}.jsonl")
            full[jitter] = (M, {x["i"]: x for x in C.LINES})
        whole = full[jitter]
        S = setup(f"{dumps}/repro-{jitter}-{cls.replace(' ', '-')}.jsonl")
        sub = C.LINES[0]
        p0, d = tuple(sub["p0"]), tuple(sub["d"])
        assert (p0, d) == (tuple(whole[1][line]["p0"]), tuple(whole[1][line]["d"]))
        print(f"jitter {jitter}, {cls}, line {line}: sub-mesh located cell {sub['cell']}, fate {sub['fate']}, sum - length {sub['err']!r}, steps {sub['steps']}")
        for name, M, ids in (("sub-mesh", S, range(len(cells))), ("full mesh", whole[0], cells)):
            C.M = M
            E = Exact(M, p0, d)
            for k, c in enumerate(ids):
                iv = E.interval(c)
                print(f"  {name}: cell {k} (mesh cell {cells[k]}) exact line interval {None if iv is None else [float(x) for x in iv]}")
                for f in M.cell_faces[c]:
                    ring = {M.verts[v] for v in M.faces[f].ring}
                    opp = next(i for i, p in enumerate(corners[jitter, cls, k]) if p not in ring)
                    md, sl, nd, sl0 = face_at(M, E, c, f, p0)
                    print(f"    opposite corner {opp} float n.d {md!r} float slack {sl!r} exact n.d {float(nd)!r} exact slack sign {(sl0 > 0) - (sl0 < 0)}")


if __name__ == "__main__":
    if sys.argv[1] == "starts":
        starts(sys.argv[2], sys.argv[3])
        sys.exit(0)
    {"line4409": line4409, "skips": skips, "repro": repro}[sys.argv[1]](setup(sys.argv[2]))
