#!/usr/bin/env python3
"""Print the call tree of one thread of a macOS `sample` file with Rust v0 names shortened.

usage: sampree.py <sample.txt> <thread-substring-or-'main'> <min-percent> [max-depth]
Percent is of that thread's samples. Chains where a single child holds >= 97 % of its parent
are collapsed (the child is printed on the same line after '>').
"""
import re, sys

line_re = re.compile(r"^([ +!:|]*?)(\d+) (.*)$")


def short(sym):
    if not sym.startswith("_R"):
        return sym
    s, i, out = sym[2:], 0, []
    while i < len(s):
        c = s[i]
        if c.isdigit():
            j = i
            while j < len(s) and s[j].isdigit():
                j += 1
            n = int(s[i:j])
            if j < len(s) and s[j] == "_":
                j += 1
            ident = s[j : j + n]
            out.append(ident)
            i = j + n
            continue
        m = re.match(r"[sB][0-9a-zA-Z]*_", s[i:])
        if m and (c == "B" or (i > 0 and s[i - 1].isupper())):
            i += m.end()
            continue
        i += 1
    # drop closure / impl noise, keep the last 3 path parts
    parts = [p for p in out if p]
    return "::".join(parts[-3:]) if parts else sym[:60]


def main():
    path, which, minpct = sys.argv[1], sys.argv[2], float(sys.argv[3])
    maxd = int(sys.argv[4]) if len(sys.argv) > 4 else 40
    nodes = []  # (depth, n, name) of the chosen thread
    cur_ok = False
    in_graph = False
    for raw in open(path, errors="replace"):
        raw = raw.rstrip("\n")
        if raw.startswith("Call graph:"):
            in_graph = True
            continue
        if raw.startswith("Total number in stack"):
            break
        if not in_graph:
            continue
        m = line_re.match(raw)
        if not m:
            continue
        depth, n, rest = len(m.group(1)), int(m.group(2)), m.group(3)
        if re.match(r"Thread_\d+", rest):
            cur_ok = (which == "main" and "main-thread" in rest) or (which != "main" and which in rest)
            if cur_ok:
                nodes.append((-1, n, "THREAD"))
            continue
        if cur_ok:
            name = re.sub(r"\s+\(in .*", "", rest)
            name = re.sub(r"\s+\+\s+\d+.*", "", name)
            nodes.append((depth, n, short(name)))
    if not nodes:
        print("no such thread")
        return
    total = nodes[0][1]
    # build children lists
    kids = {}
    stack = []
    for idx, (d, n, name) in enumerate(nodes):
        while stack and nodes[stack[-1]][0] >= d:
            stack.pop()
        if stack:
            kids.setdefault(stack[-1], []).append(idx)
        stack.append(idx)

    def walk(idx, level):
        d, n, name = nodes[idx]
        line = f"{n:7d} {100 * n / total:5.1f}% {name}"
        cur = idx
        while True:
            ks = [k for k in kids.get(cur, []) if nodes[k][1] >= 0.01 * minpct * total]
            if len(ks) == 1 and nodes[ks[0]][1] >= 0.97 * nodes[cur][1]:
                cur = ks[0]
                line += " > " + nodes[cur][2]
                continue
            break
        print("  " * level + line[:260])
        if level < maxd:
            for k in sorted(ks, key=lambda k: -nodes[k][1]):
                walk(k, level + 1)

    walk(0, 0)


main()
