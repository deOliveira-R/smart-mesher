#!/usr/bin/env python3
"""W6-16 RUST stage 1, second half: how many of the DUMPED lines fail against the reference, per kind.
    python3 kinds.py [--n-run 40] [--n-bound 8] [--jobs 8] [--geoms ...] [--warps ...]
Stage 1 shows that the compiled rule walks these lines as the Python does; this judges the same lines with the judges of the
Python harness, imported unchanged: `bound.task` (kinds `bound/*`) and `run.task` (kinds `run/*`), rule `flight2x_forced`.
The lines are taken from `dump.task` itself (its `L` records) and every kind's `judged + skipped` must equal its dumped
lines. The hash printed is that of the dump text `dump.py` would write, to compare with stage 1's. Nothing is re-judged by
hand: the two wrappers below only COUNT what the judges return (a ray short of length whose walk has no chord at all; the
union of the four `run.py` failure flags)."""
import argparse
import hashlib
import multiprocessing as mp
import os
import sys

import dump
import bound
import run
from geoms import WARPS

RULE = dump.RULE
NONE = bound.NONE
FIELDS = ("lines", "fail", "lost", "wrong", "chord", "repeat", "midend", "midout", "midin", "noface", "short", "whole", "skip", "leave")

_walk, _one = bound.walk_line, run.one_line
_whole, _fail = set(), [0]


def walk_counted(M, spec, rule, cell, B, cache, *a, **k):
    res = _walk(M, spec, rule, cell, B, cache, *a, **k)
    if res != "skip" and res[0]["short"] > 0 and not any(c != NONE for c, _ in res[0]["trk"]):
        _whole.add((tuple(spec["P0"]), tuple(spec["d"])))
    return res


def one_counted(M, spec, rules, B):
    res = _one(M, spec, rules, B)
    if res != "skip":
        _fail[0] += any(j != "skip" and (j["lost"] or j["wrong"] or j["chord"] or j["repeat"]) for j in res.values())
    return res


bound.walk_line, run.one_line = walk_counted, one_counted


def case_task(a):
    g, w, o, n_run, n_bound = a
    text, _ = dump.task(a)
    dumped = {}
    for line in text.split("\n"):
        if line.startswith("L "):
            t = line.split(" ")  # L <kind> <case> seed <s> line <i>
            dumped.setdefault((t[1], int(t[4])), []).append(int(t[6]))
    out = {}
    for (name, seed), idx in sorted(dumped.items()):
        family, kind = name.split("/", 1)
        x = out.setdefault((name, w == 0), dict(dict.fromkeys(FIELDS, 0), missing=0.0, first=None, dumped=0))
        x["dumped"] += len(idx)
        if family == "bound":
            _whole.clear()
            _, acc, _, _, _ = bound.task((g, w, o, seed, kind, 0, max(idx) + 1, (RULE,)))
            v = acc[RULE]
            for f in FIELDS:
                if f != "whole":
                    x[f] += v[f]
            x["whole"] += len(_whole)
            x["missing"] = max(x["missing"], v["missing"])
            first = v["first"]
        else:
            _fail[0] = 0
            _, acc, skipped, _, _, _, _ = run.task((g, w, o, seed, kind, 0, max(idx) + 1, (RULE,)))
            v = acc[RULE]
            for f in ("lines", "lost", "wrong", "chord", "repeat"):
                x[f] += v[f]
            x["skip"] += skipped + v["rskip"]
            x["fail"] += _fail[0]
            first = v["first"]
        x["first"] = x["first"] or first
    return text, out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n-run", type=int, default=40)
    ap.add_argument("--n-bound", type=int, default=8)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--geoms", default="a,b,c,d,e,f")
    ap.add_argument("--warps", default="0," + ",".join(str(w) for w in WARPS))
    a = ap.parse_args()
    tasks = [(g, float(w), o, a.n_run, a.n_bound) for g in a.geoms.split(",") for w in a.warps.split(",") for o in ("origin", "offset")]
    sha, agg = hashlib.sha256(), {}
    with mp.Pool(a.jobs) as pool:
        for k, (text, out) in enumerate(pool.imap(case_task, tasks, chunksize=1)):
            sha.update(text.encode())
            for key, v in out.items():
                x = agg.setdefault(key, dict(dict.fromkeys(FIELDS, 0), missing=0.0, first=None, dumped=0))
                for f in FIELDS + ("dumped",):
                    x[f] += v[f]
                x["missing"] = max(x["missing"], v["missing"])
                x["first"] = x["first"] or v["first"]
            print(f"  {k + 1}/{len(tasks)} meshes", file=sys.stderr, flush=True)
    bad = [k for k, v in agg.items() if v["lines"] + v["skip"] != v["dumped"]]
    print(f"W616|k|dump sha256 {sha.hexdigest()}|kinds whose judged + skipped differ from dumped: {bad or 'none'}")
    print("W616|k| kind | faces | dumped | judged | skipped | failing | lost | wrong cell | chord off | repeated | ends / enters mid-face | no face | short of length: in part / whole (most) | leaves at start |")
    for name, flat in sorted(agg):
        v = agg[(name, flat)]
        print(f"W616|k| {name} | {'planar' if flat else 'warped'} | {v['dumped']} | {v['lines']} | {v['skip']} | {v['fail']} | {v['lost']} | {v['wrong']} | {v['chord']} | "
              f"{v['repeat']} | {v['midout']} / {v['midin']} | {v['noface']} | {v['short'] - v['whole']} / {v['whole']} ({v['missing']:.4g}) | {v['leave']} |")
    for key in sorted(agg):
        if agg[key]["first"]:
            print(f"W616|kfirst|{key[0]}|{'planar' if key[1] else 'warped'}|{agg[key]['first']}")
    tot = {f: sum(v[f] for v in agg.values()) for f in FIELDS + ("dumped",)}
    print(f"W616|k|TOTAL|{tot}")
    if bad:
        sys.exit(1)


if __name__ == "__main__":
    main()
