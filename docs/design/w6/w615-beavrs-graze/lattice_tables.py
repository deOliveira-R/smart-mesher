#!/usr/bin/env python3
"""W6-16 LATT: tables of the `W616|` rows of one or more job summaries. Usage: lattice_tables.py summary.txt...

Per mesh and set: totals by each field of the row key (offset, axis, pitch, subset, ...), the histograms of the lost
rays, and the first failing ray of each kind (rows in the order the harness printed them: offset 0 first)."""
import re
import sys
from collections import defaultdict

rows, hist, first = {}, defaultdict(int), {}
for path in sys.argv[1:]:
    for line in open(path):
        f = line.rstrip("\n").split("|")
        if len(f) < 5 or f[0] != "W616" or f[1] not in ("mesh", "straight") or f[2] not in ("a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "el", "fl", "hl", "il"):
            continue
        i = next(i for i, x in enumerate(f) if i >= 3 and (x == "hist" or x.startswith("first ") or re.fullmatch(r"rays \d+", x)))
        ident, tag = (f[1], f[2], tuple(f[3:i])), f[i]
        if tag == "hist":
            hist[ident + (f[i + 1], f[i + 2])] += int(f[i + 3])
        elif tag.startswith("first "):
            first[ident + (tag[6:],)] = "|".join(f[i + 1 :])
        else:
            rows[ident] = [int(x.rsplit(" ", 1)[1]) for x in f[i:]]

COLS = ["rays", "lost", "at start", "zero", "sum", "flat rays", "flat lost", "flat zero", "flat sum",
        "wrong", "wrong>1cm", "wrong>1e-3", "flat wrong", "lost, wrong"]


def table(title, groups):
    print(f"\n#### {title}\n")
    print("| key | " + " | ".join(COLS) + " | lost % |")
    print("|---" * (len(COLS) + 2) + "|")
    for k, v in groups.items():
        print(f"| {k} | " + " | ".join(str(x) for x in v) + f" | {100 * v[1] / v[0] if v[0] else 0:.3g} |")


def grouped(mesh, st, part):
    out = {}
    for (m, s, key), v in rows.items():
        if (m, s) == (mesh, st):
            k = part(key)
            out[k] = [a + b for a, b in zip(out.get(k, [0] * len(v)), v)]
    return out


NAMES = {"a": ["axis", "pitch", "offset"], "b": ["angles", "polar"], "c": ["layer", "subset", "offset"], "d": ["directions", "offset"],
         "e": ["subset", "direction"], "f": ["edges"], "g": ["plane"], "h": ["direction"], "i": ["offset", "shift"],
         "j": ["kind"], "el": ["level", "subset", "direction"], "fl": ["level", "edges"], "hl": ["level", "direction"],
         "il": ["level", "offset", "shift"]}
for st, names in NAMES.items():
    for mesh in ("mesh", "straight"):
        if not any((m, s) == (mesh, st) for m, s, _ in rows):
            continue
        print(f"\n### set {st}, {mesh}")
        table("total", grouped(mesh, st, lambda k: "all"))
        for j, n in enumerate(names):
            table(f"by {n}", grouped(mesh, st, lambda k, j=j: k[j]))
        what = defaultdict(lambda: defaultdict(int))
        for (m, s, key, h, v), n in hist.items():
            if (m, s) == (mesh, st):
                what[h][v] += n
        for h, vals in sorted(what.items()):
            print(f"- {h}: " + ", ".join(f"{v} {n}" for v, n in sorted(vals.items(), key=lambda x: -x[1])))
        for kind in ("lost", "lost in flight", "lost in flat part", "lost after more than twice the chord", "lost on a warped face",
                     "wrong cell", "wrong cell over 1 cm", "zero", "sum"):
            hit = next(((k, first[(mesh, st, k, kind)]) for m, s, k in rows if (m, s) == (mesh, st) and (mesh, st, k, kind) in first), None)
            print(f"- first {kind}: " + (f"[{' / '.join(hit[0])}] {hit[1]}" if hit else "none"))
        # Over ALL rows of the set: the largest step and walk (a row prints "value | ray"), then every ray past its chord that
        # the harness kept (60 a row).
        for kind in ("max longest step", "max longest walk", "max wrong length"):
            hits = [(float(t.split("|")[0]), k[2], t) for k, t in first.items() if k[0] == mesh and k[1] == st and k[3] == kind]
            if hits:
                v, key, t = max(hits, key=lambda h: h[0])
                print(f"- {kind}: [{' / '.join(key)}] {t}")
        for k, t in first.items():
            if k[0] == mesh and k[1] == st and k[3].startswith("past "):
                print(f"- {k[3]}: [{' / '.join(k[2])}] {t}")
