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
        if len(f) < 5 or f[0] != "W616" or f[1] not in ("mesh", "straight") or f[2] not in ("a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "el", "fl", "hl", "il", "dp", "kp", "km", "pr", "ap"):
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
         "il": ["level", "offset", "shift"], "dp": ["plane", "directions", "offset"], "kp": ["plane", "angles"],
         "km": ["kind"], "pr": ["row", "zone"], "ap": ["axis", "grid", "position", "zone"]}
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


# ---- the tables added after the third review ---------------------------------------------------------------------------
def cell(t):
    return f"{t['lost']:,} of {t['rays']:,} ({pc(t['lost'], t['rays'])})"


def both(st, pred=lambda k: True):
    """rays | lost | zero-step rays | chord sums over the bound, then the straightened mesh's lost / zero / sum."""
    m, c = total("mesh", st, pred), total("straight", st, pred)
    return f"{m['rays']:,} | {m['lost']:,} ({pc(m['lost'], m['rays'])}) | {m['zero']:,} | {m['sum']:,} | {c['lost']:,} / {c['zero']:,} / {c['sum']:,}"


HEAD = "| {} | rays | lost | zero-step rays | chord sum over the bound | straightened: lost / zero / sum |"


def present(st):
    return any(s == st for m, s, k in rows)


if any(present(s) for s in ("j", "el", "fl", "hl", "il")):
    print("\n## Sets j and el to il, all four counts (section 4.2)\n")
    print(HEAD.format("set") + "\n" + "|---" * 6 + "|")
    for st in ("j", "el", "fl", "hl", "il"):
        print(f"| {st} | {both(st)} |")

if present("dp"):
    print("\n## Set d by plane (section 4.3): lost at offset 0 and at the eight shifts, mesh as it is\n")
    print("| plane | offset 0: x and y rows | offset 0: angles | offset 0: all | shifted: all | zero-step rays | sum over the bound |")
    print("|---" * 7 + "|")
    planes_ = sorted({k[0] for m, s, k in rows if s == "dp"}, key=lambda z: float(z.split()[1]) if z.startswith("z ") else 1e9)
    zero = lambda k: k[2] == "offset +0e0"
    for z in planes_:
        ax = total("mesh", "dp", lambda k: k[0] == z and zero(k) and k[1].startswith("axis"))
        an = total("mesh", "dp", lambda k: k[0] == z and zero(k) and not k[1].startswith("axis"))
        al = total("mesh", "dp", lambda k: k[0] == z and zero(k))
        sh = total("mesh", "dp", lambda k: k[0] == z and not zero(k))
        t = total("mesh", "dp", lambda k: k[0] == z)
        print(f"| {z} | {cell(ax)} | {cell(an)} | {cell(al)} | {cell(sh)} | {t['zero']:,} | {t['sum']:,} |")
    print(f"| all | | | {cell(total('mesh', 'dp', zero))} | {cell(total('mesh', 'dp', lambda k: not zero(k)))} | | |")
    print(f"| straightened, all | | | | | lost {total('straight', 'dp')['lost']:,} of {total('straight', 'dp')['rays']:,} | |")
    print("\nBy offset, warped plane z 40.5200 against all other planes:\n")
    print("| offset | z 40.5200 | all other planes |\n|---|---|---|")
    for o in [k for k in dict.fromkeys(key[2] for m, s, key in rows if s == "dp")]:
        a = total("mesh", "dp", lambda k: k[2] == o and k[0] == "z 40.5200")
        b = total("mesh", "dp", lambda k: k[2] == o and k[0] != "z 40.5200")
        print(f"| {o} | {cell(a)} | {cell(b)} |")

if present("kp"):
    print("\n## Box laydown in each warped plane (section 4.11)\n")
    print("| plane | 4 angles | 8 | 16 | 32 | all: rays | lost | zero-step rays | sum | wrong over 1e-3 / any wrong |")
    print("|---" * 10 + "|")
    for z in sorted({k[0] for m, s, k in rows if s == "kp"}, key=lambda z: float(z.split()[1])):
        by = [cell(total("mesh", "kp", lambda k: k[0] == z and k[1] == f"{n} angles")) for n in (4, 8, 16, 32)]
        t = total("mesh", "kp", lambda k: k[0] == z)
        print(f"| {z} | " + " | ".join(by) + f" | {t['rays']:,} | {t['lost']:,} | {t['zero']:,} | {t['sum']:,} | {t['wrong>1e-3']:,} / {t['wrong']:,} |")
    print("\n" + HEAD.format("set") + "\n" + "|---" * 6 + "|")
    print(f"| kp | {both('kp')} |")
    print(f"- kp wrong cell, not lost: any {total('mesh', 'kp')['wrong']:,}, over 1 cm {total('mesh', 'kp')['wrong>1cm']:,}, over 1e-3 {total('mesh', 'kp')['wrong>1e-3']:,}; lost with wrong before {total('mesh', 'kp')['lost, wrong']:,}")

for st, title in (("km", "Laydowns at layer mid heights (section 4.11)"), ("pr", "Plot slice rows (section 4.12)")):
    if not present(st):
        continue
    print(f"\n## {title}\n")
    print(HEAD.format("row") + " wrong: any / over 1 cm |\n" + "|---" * 7 + "|")
    for key in dict.fromkeys(k for m, s, k in rows if s == st and m == "mesh"):
        t = total("mesh", st, lambda k: k == key)
        print(f"| {' / '.join(key)} | {both(st, lambda k: k == key)} | {t['wrong']:,} / {t['wrong>1cm']:,} |")
    t = total("mesh", st)
    print(f"| all | {both(st)} | {t['wrong']:,} / {t['wrong>1cm']:,} |")

if present("a"):
    print("\n## Set a, x- and y-parallel rows over the rays outside the flat part, offset 0 (section 4.4)\n")
    print("| pitch | x: all rays | x: outside the flat part | y: all rays | y: outside the flat part |\n|---|---|---|---|---|")
    for p in dict.fromkeys(k[1] for m, s, k in rows if s == "a"):
        out = []
        for ax in ("axis x", "axis y"):
            t = total("mesh", "a", lambda k: k == (ax, p, "offset +0e0"))
            nf, lost = t["rays"] - t["flat rays"], t["lost"] - t["flat lost"]
            out += [f"{t['lost']:,} of {t['rays']:,} ({pc(t['lost'], t['rays'])})", f"{lost:,} of {nf:,} ({pc(lost, nf)})"]
        print(f"| {p.split(' ', 1)[1]} | " + " | ".join(out) + " |")

if present("ap"):
    print("\n## Set a rows by position and z zone, offset 0: positions that lose (section 4.4)\n")
    zones = ["z below 40.52", "z 40.52 to 99", "z 99 to 364", "z 364 to 402.51", "z above 402.51"]
    print("| axis, grid, position | " + " | ".join(zones) + " |\n" + "|---" * 6 + "|")
    keys = list(dict.fromkeys(k[:3] for m, s, k in rows if s == "ap" and m == "mesh"))
    none = 0
    for key in keys:
        if not total("mesh", "ap", lambda k: k[:3] == key)["lost"]:
            none += 1
            continue
        print(f"| {', '.join(key)} | " + " | ".join(cell(total("mesh", "ap", lambda k: k[:3] == key and k[3] == z)) for z in zones) + " |")
    print(f"\n{none} of {len(keys)} (axis, grid, position) lose nothing. Totals {cell(total('mesh', 'ap'))}; straightened lost {total('straight', 'ap')['lost']}.")
