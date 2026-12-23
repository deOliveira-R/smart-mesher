#!/usr/bin/env python3
"""W6-16 RUST section 1.1: are the zeros of the dump's sample properties of the kinds? Every kind that shows no failure on
the rule's own line (43 of 67) is run again with more lines per case.
    python3 zeros.py <first-lines out> [--jobs 8]
Python only. Generators, judges and bound are the harness's, imported unchanged; the two references are `truth.py`'s.
Rule `flight2x_forced`, seed 1, geometries a to f (a to d for `run/*`), warps 0, 0.00775, 0.05, 0.2, both offsets, 60 lines
per case (150 for `run/*`). The review's run had the same parameters with `run/edge` and `run/start_edge` on b to d."""
import argparse
import multiprocessing as mp
import os
import sys

import truth  # installs the counting wrappers on bound.walk_line and run.one_line
import bound
import run
import lines as LN

RULE = "flight2x_forced"
N_BOUND, N_RUN = 60, 150
WARPS = (0.0, 0.00775, 0.05, 0.2)
FIELDS = ("lines", "skip", "fail", "lost", "wrong", "chord", "repeat", "short")
# the 24 failing kinds of section 1.1's first table; everything else there is one of "the other 43"
FAILING = {"audit", "enter_outside/apex/graze", "gate", "in_face/start", "in_face/through", "reflect/apex", "reflect/edge",
           "reflect/vertex", "start_boundary/apex/tan", "start_boundary/apex/tantilt", "start_boundary/edge/tan",
           "start_boundary/face/tan", "start_boundary/vertex/tan", "start_boundary/vertex/tantilt"} | {
    f"touch_hull/{w}/{c}/exact" for w in ("apex", "edge", "vertex") for c in ("enter", "graze", "inside")} | {
    "touch_hull/vertex/cross/exact"}


def tasks():
    kinds = [("run", k) for k in LN.KINDS] + [("bound", k) for k in LN.BOUND_KINDS if k not in FAILING]
    assert len(FAILING) == 24 and len(kinds) == 43, (len(FAILING), len(kinds))
    for mode in truth.MODES:
        for family, kind in kinds:
            for g in ("abcd" if family == "run" else "abcdef"):
                for w in WARPS:
                    for o in ("origin", "offset"):
                        p = kind.split("/")
                        if p[0] == "touch_hull" and p[2] in ("inside", "enter") and (g not in LN.NONCONVEX or w == 0):
                            continue  # as dump.task
                        yield mode, family, kind, g, w, o


def one(a):
    mode, family, kind, g, w, o = a
    bound.get_ref, run.Line = (truth._LINE_REF, truth._LINE) if mode == "line" else (truth.ray_ref, truth.RayLine)
    if family == "bound":
        v = bound.task((g, w, o, 1, kind, 0, N_BOUND, (RULE,)))[1][RULE]
        out = {f: v[f] for f in FIELDS}
    else:
        truth._fail.clear()
        _, acc, skipped, _, _, _, _ = run.task((g, w, o, 1, kind, 0, N_RUN, (RULE,)))
        v = acc[RULE]
        out = {f: v.get(f, 0) for f in FIELDS}
        out["skip"], out["fail"] = skipped + v["rskip"], truth._fail.get(RULE, 0)
    return a, out, v["first"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    a = ap.parse_args()
    agg, first = {}, {}
    todo = list(tasks())
    with mp.Pool(a.jobs) as pool:
        for i, ((mode, family, kind, g, w, o), v, fi) in enumerate(pool.imap(one, todo, chunksize=2)):
            key = (f"{family}/{kind}", mode)
            x = agg.setdefault(key, dict(dict.fromkeys(FIELDS, 0), flat=0))
            for f in FIELDS:
                x[f] += v[f]
            x["flat"] += v["fail"] if w == 0 else 0
            if v["fail"] and key not in first:
                first[key] = f"{g}/{w}/{o}|{fi}"
            if i % 100 == 0:
                print(f"  {i}/{len(todo)}", file=sys.stderr, flush=True)
    print("W616|z| kind | reference | judged | skipped | failing (on a flat mesh) | lost | wrong cell | chord | repeated | short |")
    for (name, mode), x in sorted(agg.items()):
        print(f"W616|z| {name} | {mode} | {x['lines']} | {x['skip']} | {x['fail']} ({x['flat']}) | {x['lost']} | {x['wrong']} | "
              f"{x['chord']} | {x['repeat']} | {x['short']} |")
    for mode in truth.MODES:
        bad = sorted(k[0] for k, x in agg.items() if k[1] == mode and x["fail"])
        print(f"W616|ztot| {mode} | kinds with a failure: {len(bad)} of 43 | {', '.join(bad)} |")
    with open(a.out, "w") as f:
        for (name, mode), line in sorted(first.items()):
            f.write(f"W616|zfirst|{name}|{mode}|{line}\n")


if __name__ == "__main__":
    main()
