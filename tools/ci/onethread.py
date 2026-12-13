#!/usr/bin/env python3
"""Filtered RAYON_NUM_THREADS=1 test pass (W6-0a GATE item 2). See tools/ci/onethread.txt.

Reads onethread.txt (`package filter...` per line), lists the tests of the workspace test
executables, and FAILS when a package with tests has no line, a line names an unknown package, or
a filter matches no runnable (non-ignored) test of its package. Then it runs ONE cargo invocation
with the union of all filters under RAYON_NUM_THREADS=1, so the build uses the same feature set as
pass 1 (`cargo test -p <pkg> --all-features` unifies features differently and recompiles).
A libtest filter is a substring of `module::test`; a filter that also matches in another package
runs there too (a harmless superset).

  tools/ci/onethread.sh [--check] [--dump FILE]
    --check      verify the list only (lists tests, runs none)
    --dump FILE  write `package<TAB>test` lines (non-ignored) to FILE (authoring aid)
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
LIST = os.path.join(HERE, "onethread.txt")
# sm-py is excluded from the workspace test run; ci.sh runs its own one-thread pass.
CARGO = ["cargo", "test", "--workspace", "--exclude", "sm-py", "--all-features"]


def package_of(pid):
    # "path+file:///x/crates/sm-rt#sm-rt@0.0.0" or "sm-rt 0.0.0 (path+file:///x)" (older cargo)
    if "#" in pid:
        head, tail = pid.split("#", 1)
        return tail.split("@", 1)[0] if "@" in tail else os.path.basename(head)
    return pid.split(" ", 1)[0]


def executables():
    out = subprocess.run(CARGO + ["--no-run", "--message-format=json"], cwd=ROOT, check=True,
                         stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout
    exes = []
    for line in out.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") != "compiler-artifact" or not m.get("executable") or not m["profile"]["test"]:
            continue
        if not set(m["target"]["kind"]) & {"lib", "bin", "test", "proc-macro", "rlib", "cdylib"}:
            continue
        exes.append((package_of(m["package_id"]), m["executable"]))
    return exes


def names(exe, ignored):
    args = [exe, "--list", "--format", "terse"] + (["--ignored"] if ignored else [])
    out = subprocess.run(args, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout
    return {ln[: -len(": test")] for ln in out.splitlines() if ln.endswith(": test")}


def runnable():
    """package -> set of non-ignored test names (module::test), over all its executables."""
    res = {}
    for pkg, exe in executables():
        res.setdefault(pkg, set()).update(names(exe, False) - names(exe, True))
    return res


def read_list():
    entries = []
    with open(LIST) as f:
        for n, raw in enumerate(f, 1):
            line = raw.split("#", 1)[0].split()
            if line:
                entries.append((n, line[0], line[1:]))
    return entries


def main():
    args = sys.argv[1:]
    tests = runnable()
    if args[:1] == ["--dump"]:
        with open(args[1], "w") as f:
            for pkg in sorted(tests):
                for t in sorted(tests[pkg]):
                    f.write(f"{pkg}\t{t}\n")
        return 0
    errors, union, rows, total = [], [], [], 0
    seen = set()
    for n, pkg, filters in read_list():
        seen.add(pkg)
        if pkg not in tests:
            errors.append(f"onethread.txt:{n}: unknown package or no runnable tests: {pkg}")
            continue
        if not filters:
            errors.append(f"onethread.txt:{n}: {pkg} has no filter")
        matched = set()
        for flt in filters:
            hit = {t for t in tests[pkg] if flt in t}
            if not hit:
                errors.append(f"onethread.txt:{n}: filter '{flt}' matches no runnable test of {pkg}")
            matched |= hit
            if flt not in union:
                union.append(flt)
        rows.append((pkg, len(matched), len(tests[pkg])))
        total += len(matched)
    for pkg in sorted(set(tests) - seen):
        if tests[pkg]:
            errors.append(f"{pkg} has {len(tests[pkg])} runnable tests and no line in onethread.txt")
    print(f"onethread: {len(rows)} packages, {len(union)} filters, {total} of "
          f"{sum(len(v) for v in tests.values())} runnable tests selected", flush=True)
    for pkg, k, n_all in rows:
        print(f"  {pkg:20s} {k:5d} of {n_all:5d}")
    # Flush before cargo writes to the same (possibly redirected, block-buffered) stream.
    sys.stdout.flush()
    if errors:
        print("onethread: FAILED", *errors, sep="\n  ", file=sys.stderr)
        return 1
    if args[:1] == ["--check"]:
        return 0
    env = dict(os.environ, RAYON_NUM_THREADS="1")
    return subprocess.run(CARGO + ["--no-fail-fast", "--"] + union, cwd=ROOT, env=env).returncode


sys.exit(main())
