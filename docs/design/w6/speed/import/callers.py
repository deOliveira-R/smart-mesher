#!/usr/bin/env python3
"""usage: callers.py <sample.txt> <thread idx> <substring> [depth=6]
Samples spent in frames whose mangled name contains <substring> (outermost occurrence on each stack),
grouped by the chain of the <depth> nearest callers."""
import sys, re, collections
f, th, sub = sys.argv[1], int(sys.argv[2]), sys.argv[3]
D = int(sys.argv[4]) if len(sys.argv) > 4 else 6
lines = open(f).read().split("\n")
ths = [i for i, l in enumerate(lines) if re.match(r"^    \d+ Thread_", l)] + [next(i for i, l in enumerate(lines) if l.startswith("Total number in stack"))]


def short(n):
    n = n.split("  (in")[0].strip()
    names = []
    k = 0
    while k < len(n):
        if n[k].isdigit() and (k == 0 or not n[k - 1].isdigit()):
            m = k
            while m < len(n) and n[m].isdigit():
                m += 1
            L = int(n[k:m])
            if 0 < L <= len(n) - m and (n[m].isalpha() or n[m] == "_"):
                names.append(n[m:m + L])
                k = m + L
                continue
        k += 1
    return "::".join(names[-2:]) if names else n[:40]


nodes = []
for l in lines[ths[th]:ths[th + 1]]:
    m = re.match(r"^([ +!:|]*?)(\d+) (\S.*)$", l)
    if m:
        nodes.append((len(m.group(1)), int(m.group(2)), m.group(3)))
out = collections.Counter()
stack = []
for d, c, raw in nodes:
    while stack and stack[-1][0] >= d:
        stack.pop()
    if sub in raw and not any(sub in s[2] for s in stack):
        out[" < ".join(short(s[2]) for s in reversed(stack[-D:]))] += c
    stack.append((d, c, raw))
for k, v in out.most_common(12):
    print(v, k)
