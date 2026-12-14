#!/usr/bin/env python3
"""usage: tree.py <sample.txt> <min-count> [thread-line-start] -> prints the main-thread call tree nodes with count >= min (inclusive samples).
Names are shortened: crate and function from the Rust v0 mangling."""
import sys, re
f, mn = sys.argv[1], int(sys.argv[2])
lines = open(f).read().split("\n")
start = next(i for i, l in enumerate(lines) if "main-thread" in l)
end = next(i for i, l in enumerate(lines) if i > start and re.match(r"^    \d+ Thread_", l))
def short(n):
    n = n.split("  (in")[0].strip()
    names = []; k = 0
    while k < len(n):
        if n[k].isdigit() and (k == 0 or not n[k-1].isdigit()):
            m = k
            while m < len(n) and n[m].isdigit(): m += 1
            L = int(n[k:m])
            if 0 < L <= len(n) - m and (n[m].isalpha() or n[m] == "_"):
                names.append(n[m:m+L]); k = m + L; continue
        k += 1
    return "::".join(names[-3:]) if names else n[:60]
for l in lines[start + 1:end]:
    m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
    if not m: continue
    pre, c, rest = m.groups()
    if int(c) < mn: continue
    loc = re.search(r"\s(\w+\.rs:\d+)", rest)
    print(f"{int(c):6d} {'-' * (len(pre.replace('!','').replace(':','').replace('|',''))//2)} {short(rest)} {loc.group(1) if loc else ''}")
