#!/usr/bin/env python3
"""Self-time (top of stack) per function of one thread of a macOS `sample` file.

usage: selft.py <sample.txt> [thread-substring] [rows]   (default thread: the main thread)
Uses the Rust v0 name shortener of sampree.py (same directory).
"""
import collections, os, re, sys

here = os.path.dirname(os.path.abspath(__file__))
src = open(os.path.join(here, "sampree.py")).read().split("def main")[0]
exec(src)
line_re = re.compile(r"^([ +!:|]*?)(\d+) (.*)$")
which = sys.argv[2] if len(sys.argv) > 2 else "main-thread"
rows = int(sys.argv[3]) if len(sys.argv) > 3 else 18
nodes, cur = [], False
for raw in open(sys.argv[1], errors="replace"):
    m = line_re.match(raw.rstrip("\n"))
    if not m:
        continue
    d, n, rest = len(m.group(1)), int(m.group(2)), m.group(3)
    if re.match(r"Thread_\d+", rest):
        cur = which in rest
        continue
    if cur:
        nodes.append((d, n, short(re.sub(r"\s+\(in .*", "", rest))))
selft = collections.Counter()
for i, (d, n, name) in enumerate(nodes):
    ch, j = 0, i + 1
    while j < len(nodes) and nodes[j][0] > d:
        if nodes[j][0] == d + 2:
            ch += nodes[j][1]
        j += 1
    selft[name] += n - ch
tot = sum(selft.values())
for k, v in selft.most_common(rows):
    print(f"{v:6d} {100 * v / tot:5.1f}% {k[:100]}")
