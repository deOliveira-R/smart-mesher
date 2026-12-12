#!/usr/bin/env python3
"""Helper of tools/bless.sh (run as `python3 -I bless.py <command> ...`).

Pure file transforms; the measuring is done by bless.sh (cargo, smesh, containers).

  census-merge OLD NEW OUT   census base OLD with the data rows of NEW (a census.sh output); the
                             header of OLD is kept, a note line is added only if a row changed
  follow FIELDS OLD NEW ROOT [--write]
                             hex values that moved between two row files (FIELDS = 3 for
                             `script|key|value`, 4 for census rows) are replaced by their new value
                             in the test sources under ROOT/crates; exits 1 when it would change
                             a file and --write is absent
  rtbench PRINT EXPECTED OUT expected_sha256.txt with the hashes `smrt-bench gen --print` measured
                             on this platform; lines the print does not cover are kept
  flat LOG SRC OUT           crates/sm-rt/tests/it/flat_golden.rs with this platform's tuples
  linuxcmp HASHES EXPECTED   compare a Linux hashes.sh output with expected.txt (prints differences)
"""

import glob
import os
import platform
import re
import sys


def osarch():
    """`macos-aarch64`, `linux-x86_64`: the tag of this machine (as census.py and sm-rt-bench)."""
    s = {"darwin": "macos"}.get(platform.system().lower(), platform.system().lower())
    m = {"arm64": "aarch64", "amd64": "x86_64"}.get(platform.machine().lower(), platform.machine().lower())
    return f"{s}-{m}"


def data_rows(path, fields):
    """{key: value} of the non-comment rows of a pipe-separated file."""
    d = {}
    with open(path, encoding="utf-8") as f:
        for ln in f:
            ln = ln.rstrip("\n")
            if not ln or ln.startswith("#"):
                continue
            p = ln.split("|", fields - 1)
            d["|".join(p[:-1])] = p[-1]
    return d


def cmd_census_merge(old, new, out):
    """Merge: data rows of NEW plus the Linux rows of OLD (never measured here), OLD's header."""
    with open(old, encoding="utf-8") as f:
        head = [ln.rstrip("\n") for ln in f if ln.startswith("#")]
    old_rows = data_rows(old, 4)
    new_rows = data_rows(new, 4)
    rows = dict(new_rows)
    for k, v in old_rows.items():
        if k.split("|")[2].startswith("linux"):
            rows[k] = v
    changed = sorted(k for k in set(rows) | set(old_rows) if rows.get(k) != old_rows.get(k))
    if changed:
        sample = ", ".join(k.rsplit("|", 1)[0] for k in changed[:6])
        more = f" and {len(changed) - 6} more" if len(changed) > 6 else ""
        head.append(
            f"# note: tools/bless.sh re-blessed {len(changed)} row(s) on {osarch()}: {sample}{more}."
        )
    with open(out, "w", encoding="utf-8") as f:
        for ln in head:
            f.write(ln + "\n")
        for k in sorted(rows):
            f.write(f"{k}|{rows[k]}\n")
    print(f"census-merge: {len(changed)} changed row(s)", file=sys.stderr)


HEX = re.compile(r"^[0-9a-f]{16}$|^[0-9a-f]{32}$|^[0-9a-f]{64}$")


def cmd_follow(fields, old, new, root, write):
    """Replace moved hex values in the test sources (exact, unambiguous substitutions only)."""
    a, b = data_rows(old, int(fields)), data_rows(new, int(fields))
    moved = {}
    for k, v in a.items():
        if k in b and b[k] != v and HEX.match(v) and HEX.match(b[k]):
            moved.setdefault(v, set()).add(b[k])
    still = set(b.values())
    todo = {}
    for v, news in sorted(moved.items()):
        if len(news) != 1:
            print(f"follow: {v} moved to {len(news)} different values; literals not rewritten")
        elif v in still:
            print(f"follow: {v} is still the value of another row; literals not rewritten")
        else:
            todo[v] = next(iter(news))
    dirty = 0
    files = sorted(glob.glob(os.path.join(root, "crates", "*", "tests", "**", "*.rs"), recursive=True))
    for p in files:
        with open(p, encoding="utf-8") as f:
            text = f.read()
        out, n = text, 0
        for v, w in todo.items():
            out, c = re.subn(rf"(?<![0-9a-fA-F]){v}(?![0-9a-fA-F])", w, out)
            n += c
        if n:
            dirty += 1
            rel = os.path.relpath(p, root)
            print(f"follow: {rel}: {n} literal(s) {'rewritten' if write else 'would be rewritten'}")
            if write:
                with open(p, "w", encoding="utf-8") as f:
                    f.write(out)
    sys.exit(1 if dirty and not write else 0)


def cmd_rtbench(printed, expected, out):
    """Replace the hash of every expected_sha256.txt line this platform produced."""
    new = {}
    with open(printed, encoding="utf-8") as f:
        for ln in f:
            if ln.strip():
                sha, name = ln.split()
                new[name] = sha
    seen = set()
    lines = []
    with open(expected, encoding="utf-8") as f:
        for ln in f:
            ln = ln.rstrip("\n")
            parts = ln.split("  ", 1)
            if len(parts) == 2 and parts[1] in new:
                seen.add(parts[1])
                ln = f"{new[parts[1]]}  {parts[1]}"
            lines.append(ln)
    for name in sorted(set(new) - seen):
        print(f"rtbench: {name} is measured but has no line in the file (not added: a new row is a decision)")
    with open(out, "w", encoding="utf-8") as f:
        f.write("".join(ln + "\n" for ln in lines))


FLAT = re.compile(r"(\w+): \(structure hash, bundle hash\) = \((0x[0-9a-f]+), (0x[0-9a-f]+)\)")


def cmd_flat(log, src, out):
    """Rewrite the structure literals and this platform's bundle literals of flat_golden.rs."""
    seen = {}
    with open(log, encoding="utf-8", errors="replace") as f:
        for m in FLAT.finditer(f.read()):
            seen.setdefault(m.group(1), (m.group(2), m.group(3)))
    if not seen:
        sys.exit("bless: flat: no tuples in the test output")
    with open(src, encoding="utf-8") as f:
        text = f.read()
    for n, (s, _) in seen.items():
        text = re.sub(rf'\("{n}", 0x[0-9a-f]+\)', f'("{n}", {s})', text)
    cfg = {
        "macos-aarch64": 'target_os = "macos", target_arch = "aarch64"',
        "linux-x86_64": 'target_os = "linux", target_arch = "x86_64"',
    }.get(osarch())
    if cfg:
        i = text.find(f"#[cfg(all({cfg}))]")
        j = text.find("};", i) if i >= 0 else -1
        if i >= 0 and j > i:
            block = text[i:j]
            for n, (_, b) in seen.items():
                block = re.sub(rf'"{n}" => Some\(0x[0-9a-f]+\)', f'"{n}" => Some({b})', block)
            text = text[:i] + block + text[j:]
    with open(out, "w", encoding="utf-8") as f:
        f.write(text)


def cmd_linuxcmp(hashes, expected):
    """Differences between a Linux hashes.sh output (`s|k|v`) and expected.txt; exit 1 if any."""
    got = data_rows(hashes, 3)
    want = data_rows(expected, 3)
    bad = 0
    for k, v in sorted(want.items()):
        if got.get(k) != v:
            print(f"linux row differs: {k}: expected {v} got {got.get(k, 'missing')}")
            bad += 1
    print(f"linux rows: {len(want) - bad} of {len(want)} equal expected.txt")
    sys.exit(1 if bad else 0)


def main():
    """Dispatch."""
    c, a = sys.argv[1], sys.argv[2:]
    if c == "census-merge":
        cmd_census_merge(*a)
    elif c == "follow":
        cmd_follow(a[0], a[1], a[2], a[3], "--write" in a[4:])
    elif c == "rtbench":
        cmd_rtbench(*a)
    elif c == "flat":
        cmd_flat(*a)
    elif c == "linuxcmp":
        cmd_linuxcmp(*a)
    else:
        sys.exit(f"bless.py: unknown command {c}")


main()
