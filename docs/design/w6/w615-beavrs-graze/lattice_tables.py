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


# The tables of sections 4.8 and 4.9 of `w616-lattice.md` (mesh rows), when the summaries carry the cell check.
def total(mesh, st, pred=lambda k: True):
    t = [0] * len(COLS)
    for (m, s, key), v in rows.items():
        if (m, s) == (mesh, st) and pred(key):
            t = [a + b for a, b in zip(t, v)]
    return dict(zip(COLS, t))


def on_margin(key):
    """A row shifted by 1e-6 cm: the cell check cannot judge it."""
    return any(x.endswith(("offset +1e-6", "offset -1e-6")) or x == "offset 1e-6" for x in key)


def pc(a, b):
    return f"{100 * a / b:.3g}%" if b else "-"


if all(len(v) == len(COLS) for v in rows.values()):
    print("\n## Wrong cells per set (section 4.8)\n")
    print("| mesh | set | rows | not lost | any | over 1 cm | over 1e-3 of the chord | flat part | lost, wrong before |")
    print("|---" * 9 + "|")
    for st in "abcdefghij":
        for mesh in ("mesh", "straight"):
            for name, pred in (("others", lambda k: not on_margin(k)), ("1e-6", on_margin)):
                t = total(mesh, st, pred)
                if t["rays"]:
                    cells = [t["rays"] - t["lost"], t["wrong"], t["wrong>1cm"], t["wrong>1e-3"], t["flat wrong"], t["lost, wrong"]]
                    print(f"| {mesh} | {st} | {name} | " + " | ".join(f"{x:,}" for x in cells) + " |")

levels = sorted({k[0] for m, s, k in rows if s == "el"}, key=lambda z: float(z.split()[1]))
if levels:
    print("\n## Lost by warped axial plane (section 4.9)\n")
    print("| z | e | f cap edges | f column edges | f diagonals | h | i | e +x vertex | e +x cap face centre |")
    print("|---" * 9 + "|")
    for z in levels:
        at = lambda st, f=lambda k: True: total("mesh", st, lambda k: k[0] == z and f(k))
        ts = [at("el")]
        ts += [at("fl", lambda k, s=s: k[1].endswith(s)) for s in ("cap edge", "column edge", "side face diagonal")]
        ts += [at("hl"), at("il")]
        ts += [at("el", lambda k, s=s: k[1] == s and k[2] == "direction +x") for s in ("vertex", "cap face centre")]
        print(f"| {z} | " + " | ".join(f"{t['lost']:,} of {t['rays']:,} ({pc(t['lost'], t['rays'])})" for t in ts) + " |")
    print("\nNot lost, wrong cell: over 1 cm / over 1e-3 of the chord, of the rays not lost.\n")
    print("| z | e | f | h | i without 1e-6 | i at 1e-6 |")
    print("|---" * 6 + "|")
    for z in levels:
        cells = []
        for st, f in (("el", None), ("fl", None), ("hl", None), ("il", False), ("il", True)):
            t = total("mesh", st, lambda k: k[0] == z and (f is None or on_margin(k) == f))
            cells.append(f"{t['wrong>1cm']:,} / {t['wrong>1e-3']:,} of {t['rays'] - t['lost']:,}")
        print(f"| {z} | " + " | ".join(cells) + " |")
