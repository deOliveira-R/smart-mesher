#!/usr/bin/env python3
"""W6-16 RUST section 3.5: rays that START FAR OUTSIDE the mesh (3e2 to 3e6 away), and the rule's dump for them.
    python3 far.py <dump out> [--n 40]
Lines: the review's set (same seeds): a uniform point of the bounding box of geometries a to f, a uniform direction, the
start moved back 3*10^e, e = 0 to 6; only e >= 2 is judged (below that the start need not be outside). Reference and
bound B = 8 eps max(R, 1) are the harness's, unchanged. Judged for today's model and `flight2x_forced`; every walk of the
rule on a judged line is written in the format of `dump.py`, so `s1.rs` compares the compiled rule with it bit for bit."""
import argparse
import random
import zlib

import dump
from core import *
from geoms import build
import bound
import run
import today
from lines import rand_unit

FIELDS = ("n", "lost", "wrong", "chord", "gap")


def judge(M, rule, P, d, ref, B):
    st = today.St(NONE, P, d)
    s, status, _, _ = run.run_ray(M, run.RULES[rule], st)
    if status != "end":
        return "lost", s, 0.0, 0.0
    t = bound.merge_thresh([q for q in s if q[0] != NONE], 1e-9)
    if [c for c, _ in t] != [c for c, _ in ref.seq]:
        return "wrong", s, 0.0, 0.0
    return "end", t, max((abs(a[1] - b[1]) for a, b in zip(t, ref.seq)), default=0.0), abs(bound.gap_of(s) - ref.gap)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--n", type=int, default=40)
    a = ap.parse_args()
    tally, first, unjudged, count = {}, None, 0, 0
    with open(a.out, "w") as f:
        for g in "abcdef":
            for w in (0.0, 0.00775, 0.05, 0.2):
                for o in ("origin", "offset"):
                    M = build(g, w, o)
                    R = max(abs(x) for v in M.verts for x in v)
                    B = 8 * EPS * max(R, 1.0)
                    lo = [min(v[k] for v in M.verts) for k in range(3)]
                    hi = [max(v[k] for v in M.verts) for k in range(3)]
                    out = [dump.mesh_text(M)[:-1]]
                    for i in range(a.n):
                        r = random.Random(zlib.crc32(f"far2/{g}/{w}/{o}/{i}".encode()))
                        P = tuple(lo[k] + r.random() * (hi[k] - lo[k]) for k in range(3))
                        d = rand_unit(r)
                        e = r.randint(0, 6)
                        P = madd3(P, d, -3 * 10.0**e)
                        if e < 2:
                            continue
                        ref = bound.get_ref(M, {}, P, d)
                        if isinstance(ref, tuple) or ref.ambig or not ref.seq:
                            unjudged += 1
                            continue
                        out.append(f"L far/{e} {g}/{w}/{o} seed 0 line {i}")
                        dump.walk_start(out, NONE, P, d)
                        try:
                            run.run_ray(M, dump.Tap(out), today.St(NONE, P, d))
                        except today.Lost:
                            pass
                        count += 1
                        for rule in ("today", dump.RULE):
                            status, t, chord, gap = judge(M, rule, P, d, ref, B)
                            x = tally.setdefault((e, rule), dict(dict.fromkeys(FIELDS, 0), mc=0.0, mg=0.0, u=0.0))
                            x["n"] += 1
                            if status != "end":
                                x[status] += 1
                                continue
                            x["chord"] += chord > B
                            x["gap"] += gap > B
                            x["mc"], x["mg"] = max(x["mc"], chord), max(x["mg"], gap)
                            x["u"] = max(x["u"], chord / (EPS * linf(P)))
                            if rule == dump.RULE and chord > B and first is None:
                                first = (f"{g}/{w}/{o} line {i}", P, d, chord, B, ref.seq, t)
                    f.write("\n".join(out) + "\n")
    print(f"W616|far|dumped {count} lines|no unambiguous reference {unjudged}")
    for (e, rule), x in sorted(tally.items()):
        print(f"W616|far|start 3e{e} away|{rule}|lines {x['n']}|lost {x['lost']}|wrong cell {x['wrong']}|chord over B {x['chord']}|outside distance over B {x['gap']}|"
              f"largest chord error {x['mc']:.3g}|largest gap error {x['mg']:.3g}|largest chord error in eps*|P0| {x['u']:.3g}")
    case, P, d, chord, B, seq, t = first
    print(f"W616|far|first failing line of the rule|{case}|P0 {P}|d {d}|chord error {chord:.3g}|B {B:.3g}|reference {seq}|walk {t}")


if __name__ == "__main__":
    main()
