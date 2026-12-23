#!/usr/bin/env python3
"""W6-16 RUST section 1.1, second table: the dumped lines of stage 1 judged against BOTH lines, for BOTH walks.
    python3 truth.py <first-lines out> [--n-run 40] [--n-bound 8] [--jobs 8] [--geoms ...] [--warps ...]
The harness's reference is on the line through o and fl(o + d) (`Line.o2`), which is the line the rule under test walks:
for the ray (o, d) that was asked for it is not independent of the rule. Here the unchanged judges (`bound.task`,
`run.task`, bound B unchanged) run twice on every line: `line` as the harness has it, and `ray` with the reference on the
exact line o + s d (rationals). ONLY the reference is swapped (`bound.get_ref`, and the `Line` that `run.one_line` builds
its reference from); the walks are the same, `core.Line` and the rules are untouched. A mirrored leg and a scatter phase
are judged on the exact line of the position and direction the walk itself holds there.
`same line` counts the dumped lines with o + d exact in doubles: on these the two references are one."""
import argparse
import hashlib
import multiprocessing as mp
import os
import struct
import sys

import dump
import core
import bound
import run
from geoms import WARPS

RULES = ("today", dump.RULE)
MODES = ("line", "ray")


def exact_sum(o, d):
    return tuple(core.Fr(o[k]) + core.Fr(d[k]) for k in range(3))


class RayLine:
    """What `run.one_line` reads of a `Line`: the second point, here the exact o + d."""

    def __init__(self, o, d):
        self.o2 = exact_sum(o, d)


def ray_ref(M, cache, o, d):
    """`bound.get_ref` on the exact line (o, d)."""
    k = (o, d)
    if k not in cache:
        P1 = exact_sum(o, d)
        ref = bound.reference(M, o, P1)
        if ref.insurface:
            ref = ("adm", bound.adm_reference(M, o, P1))
        cache[k] = ref
    return cache[k]


_LINE_REF, _LINE, _walk, _one = bound.get_ref, run.Line, bound.walk_line, run.one_line
_err, _fail = {}, {}


def walk_seen(M, spec, rule, cell, B, cache, *a, **k):
    res = _walk(M, spec, rule, cell, B, cache, *a, **k)
    if res != "skip":
        j = res[0]
        x = _err.setdefault(rule, dict(err=0.0, whole=set()))
        if not (j["lost"] or j["wrong"]):
            x["err"] = max(x["err"], j.get("err", 0.0))
        if j.get("short", 0.0) > 0 and not any(c != bound.NONE for c, _ in j["trk"]):
            x["whole"].add((tuple(spec["P0"]), tuple(spec["d"])))
    return res


def one_seen(M, spec, rules, B):
    res = _one(M, spec, rules, B)
    if res != "skip":
        for name, j in res.items():
            if j != "skip":
                _fail[name] = _fail.get(name, 0) + bool(j["lost"] or j["wrong"] or j["chord"] or j["repeat"])
    return res


bound.walk_line, run.one_line = walk_seen, one_seen


def same_lines(text):
    """{(kind, seed): [indices]} of the dumped lines, and {kind: lines whose first leg has o + d exact}."""
    dumped, same, key = {}, {}, None
    for line in text.split("\n"):
        t = line.split(" ")
        if t[0] == "L":  # L <kind> <case> seed <s> line <i>
            dumped.setdefault((t[1], int(t[4])), []).append(int(t[6]))
            key = t[1]
        elif t[0] == "W" and key is not None:
            v = [struct.unpack(">d", bytes.fromhex(x))[0] for x in t[2:8]]
            o, d = v[:3], v[3:]
            same[key] = same.get(key, 0) + (exact_sum(o, d) == tuple(core.Fr(o[k] + d[k]) for k in range(3)))
            key = None
    return dumped, same


def case_task(a):
    g, w, o, n_run, n_bound = a
    text, _ = dump.task(a)
    dumped, same = same_lines(text)
    out = {}
    for mode in MODES:
        bound.get_ref, run.Line = (_LINE_REF, _LINE) if mode == "line" else (ray_ref, RayLine)
        for (name, seed), idx in sorted(dumped.items()):
            family, kind = name.split("/", 1)
            _err.clear()
            _fail.clear()
            if family == "bound":
                acc = bound.task((g, w, o, seed, kind, 0, max(idx) + 1, RULES))[1]
            else:
                _, acc, skipped, _, _, _, _ = run.task((g, w, o, seed, kind, 0, max(idx) + 1, RULES))
            for rule in RULES:
                v = acc[rule]
                x = out.setdefault((name, w == 0, mode, rule), new())
                x["dumped"] += len(idx)
                for f in ("lines", "lost", "wrong", "chord", "repeat"):
                    x[f] += v[f]
                if family == "bound":
                    seen = _err.get(rule, dict(err=0.0, whole=set()))
                    for f in ("fail", "skip", "midin", "midout", "noface", "short"):
                        x[f] += v[f]
                    x["whole"] += len(seen["whole"])
                    x["missing"] = max(x["missing"], v["missing"])
                    x["err"] = max(x["err"], seen["err"])
                else:
                    x["fail"] += _fail.get(rule, 0)
                    x["skip"] += skipped + v["rskip"]
                    x["err"] = max(x["err"], v["err"])
                x["first"] = x["first"] or v["first"]
    return text, out, same


SUMS = ("dumped", "lines", "skip", "fail", "lost", "wrong", "chord", "repeat", "midin", "midout", "noface", "short", "whole")


def new():
    return dict(dict.fromkeys(SUMS, 0), missing=0.0, err=0.0, first=None)


def add(x, v):
    for f in SUMS:
        x[f] += v[f]
    for f in ("missing", "err"):
        x[f] = max(x[f], v[f])
    x["first"] = x["first"] or v["first"]


def row(x):
    return (f"{x['dumped']} | {x['lines']} | {x['skip']} | {x['fail']} | {x['lost']} | {x['wrong']} | {x['chord']} | {x['repeat']} | "
            f"{x['midout']} / {x['midin']} | {x['noface']} | {x['short'] - x['whole']} / {x['whole']} ({x['missing']:.4g}) | {x['err']:.3g}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--n-run", type=int, default=40)
    ap.add_argument("--n-bound", type=int, default=8)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--geoms", default="a,b,c,d,e,f")
    ap.add_argument("--warps", default="0," + ",".join(str(w) for w in WARPS))
    a = ap.parse_args()
    tasks = [(g, float(w), o, a.n_run, a.n_bound) for g in a.geoms.split(",") for w in a.warps.split(",") for o in ("origin", "offset")]
    sha, agg, same = hashlib.sha256(), {}, {}
    with mp.Pool(a.jobs) as pool:
        for k, (text, out, s) in enumerate(pool.imap(case_task, tasks, chunksize=1)):
            sha.update(text.encode())
            for key, v in out.items():
                add(agg.setdefault(key, new()), v)
            for name, n in s.items():
                same[name] = same.get(name, 0) + n
            print(f"  {k + 1}/{len(tasks)} meshes", file=sys.stderr, flush=True)
    bad = sorted({k[0] for k, v in agg.items() if v["lines"] + v["skip"] != v["dumped"]})
    print(f"W616|t|dump sha256 {sha.hexdigest()}|kinds whose judged + skipped differ from dumped: {bad or 'none'}")
    head = "dumped | judged | skipped | failing | lost | wrong cell | chord | repeated | ends / enters mid-face | no face | short: part / whole (most) | largest error"
    print(f"W616|t| kind | faces | reference | walk | same line | {head} |")
    for name, flat, mode, rule in sorted(agg):
        print(f"W616|t| {name} | {'planar' if flat else 'warped'} | {mode} | {rule} | - | {row(agg[(name, flat, mode, rule)])} |")
    kinds, tot = {}, {}
    for (name, flat, mode, rule), v in agg.items():
        add(kinds.setdefault((name, mode, rule), new()), v)
        add(tot.setdefault((mode, rule), new()), v)
    print(f"W616|tk| kind | reference | walk | same line | {head} |")
    for name, mode, rule in sorted(kinds):
        print(f"W616|tk| {name} | {mode} | {rule} | {same.get(name, 0)} | {row(kinds[(name, mode, rule)])} |")
    for mode, rule in sorted(tot):
        print(f"W616|ttot| all | {mode} | {rule} | {sum(same.values())} | {row(tot[(mode, rule)])} |")
    with open(a.out, "w") as f:
        for name, mode, rule in sorted(kinds):
            if mode == "ray" and kinds[(name, mode, rule)]["first"]:
                f.write(f"W616|tfirst|{name}|{rule}|{kinds[(name, mode, rule)]['first']}\n")
    if bad:
        sys.exit(1)


if __name__ == "__main__":
    main()
