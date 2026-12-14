#!/usr/bin/env python3
"""usage: selfsum.py <sample.txt> [N] [thread index: 0 main, 1.. workers] -> main-thread self samples by function, and inclusive samples by function (recursion counted once per stack), top N.
Rust v0 names are cut to the last identifiers."""
import sys, re, collections
f = sys.argv[1]; N = int(sys.argv[2]) if len(sys.argv) > 2 else 40
TH = int(sys.argv[3]) if len(sys.argv) > 3 else 0  # 0 = main thread, k = k-th other thread
lines = open(f).read().split("\n")
ths = [i for i, l in enumerate(lines) if re.match(r"^    \d+ Thread_", l)] + [next(i for i, l in enumerate(lines) if l.startswith("Total number in stack"))]
start = ths[TH]; end = ths[TH + 1]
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
nodes = []  # (depth, count, name)
for l in lines[start:end]:
    m = re.match(r"^([ +!:|]*?)(\d+) (\S.*)$", l)
    if not m: continue
    pre, c, rest = m.groups()
    nodes.append((len(pre), int(c), short(rest)))
selfc = collections.Counter(); incl = collections.Counter()
stack = []
for i, (d, c, n) in enumerate(nodes):
    while stack and stack[-1][0] >= d: stack.pop()
    stack.append((d, c, n, 0))
    # self = c - sum of direct children counts
    ch = 0; j = i + 1
    while j < len(nodes) and nodes[j][0] > d:
        if nodes[j][0] == (nodes[i + 1][0] if i + 1 < len(nodes) else 0): ch += nodes[j][1]
        j += 1
    selfc[n] += c - ch
    seen = {s[2] for s in stack}
for i, (d, c, n) in enumerate(nodes):
    pass
# inclusive without double counting: walk with stack of names
stack = []
for d, c, n in nodes:
    while stack and stack[-1][0] >= d: stack.pop()
    if not any(s[1] == n for s in stack): incl[n] += c
    stack.append((d, n))
print("MAIN THREAD total", nodes[0][1])
print("-- self"); [print(f"{c:7d} {n}") for n, c in selfc.most_common(N)]
print("-- inclusive"); [print(f"{c:7d} {n}") for n, c in incl.most_common(N * 2)]
