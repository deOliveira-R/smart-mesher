#!/usr/bin/env python3
"""Print the main thread of a macOS `sample` call graph as a pruned tree with crude Rust v0 demangling.
usage: top.py <file.sample> [min-percent=3] [max-depth=60]"""
import re, sys
def dm(s):
    s = s.split("  (in")[0].strip()
    s = re.sub(r"C[sc][0-9A-Za-z]{1,12}_", "C", s)
    out, i = [], 0
    while i < len(s):
        m = re.match(r"(\d+)", s[i:])
        if m and i > 0 and (s[i-1].isalpha() or s[i-1] == "_"):
            n = int(m.group(1)); j = i + len(m.group(1))
            if j + n <= len(s) and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", s[j:j+n]) and n > 1:
                out.append(s[j:j+n]); i = j + n; continue
        i += 1
    return "::".join(out[-4:]) if out else s[:50]
lines = open(sys.argv[1]).read().split("\n")
thr = float(sys.argv[2]) if len(sys.argv) > 2 else 3.0
maxd = int(sys.argv[3]) if len(sys.argv) > 3 else 60
st = next(i for i, l in enumerate(lines) if l.startswith("Call graph:"))
en = next(i for i, l in enumerate(lines) if l.startswith("Total number in stack") or l.startswith("Sort by top"))
nodes = []
for l in lines[st+1:en]:
    m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
    if not m: continue
    pre, cnt, rest = m.groups()
    # depth: each level adds 2 columns in the prefix; thread header has depth 0 with no prefix
    nodes.append((len(pre) // 2, int(cnt), rest))
# first thread is main; stop at the next depth-0 line
tot = None; res = []
import os
base = nodes[0][0]
heads = [k for k, (d, c, r) in enumerate(nodes) if d == base]
sel = int(os.environ.get("THREAD", "0"))
if sel >= len(heads): sel = 0
nodes = nodes[heads[sel]:]
for k, (d, c, r) in enumerate(nodes):
    if k > 0 and d <= base: break
    if k == 0:
        tot = c; print("thread", sel, nodes[0][2][:60]); continue
    res.append((d - base, c, r))
print("main-thread samples", tot)
for d, c, r in res:
    if 100.0 * c / tot < thr or d > maxd: continue
    loc = re.search(r"\s(\S+\.rs:\d+)\s*$", r)
    print(f"{'  ' * min(d, 40)}{100.0*c/tot:5.1f}% {dm(r)} {loc.group(1) if loc else ''}")

# self time by (function, file:line): self = count - sum(children), main thread and all other threads together
if len(sys.argv) > 4 and sys.argv[4] == "self":
    allnodes = []
    for l in lines[st+1:en]:
        m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
        if m: allnodes.append((len(m.group(1)) // 2, int(m.group(2)), m.group(3)))
    agg, tots = {}, 0
    for i, (d, c, r) in enumerate(allnodes):
        ch = 0
        for d2, c2, _ in allnodes[i+1:]:
            if d2 <= d: break
            if d2 == d + 1: ch += c2
        s = c - ch
        if s > 0 and "psynch_cvwait" not in r and "swtch_pri" not in r and "__ulock_wait" not in r:
            loc = re.search(r"\s(\S+\.rs:\d+)\s*$", r)
            k = (dm(r), loc.group(1) if loc else "")
            agg[k] = agg.get(k, 0) + s; tots += s
    print("self samples (busy threads)", tots)
    for k, v in sorted(agg.items(), key=lambda x: -x[1])[:25]:
        print(f"{100.0*v/tots:5.1f}% {v:6d} {k[0]} {k[1]}")

# inclusive share of a substring (outermost occurrences only, main thread): top.py f 0 0 incl <substr>...
if len(sys.argv) > 4 and sys.argv[4] == "incl":
    base = nodes[0][0]
    for sub in sys.argv[5:]:
        tot_s, skip_depth = 0, None
        for k, (d, c, r) in enumerate(nodes):
            if k > 0 and d <= base: break
            if skip_depth is not None and d > skip_depth: continue
            skip_depth = None
            if sub in dm(r) or sub in r:
                tot_s += c; skip_depth = d
        print(f"{100.0*tot_s/nodes[0][1]:5.1f}% {tot_s:6d} samples  inclusive of `{sub}`")

# callers of a function (all threads): top.py f 0 0 callers <substr> -> parent chains by sample count
if len(sys.argv) > 4 and sys.argv[4] == "callers":
    sub = sys.argv[5]
    allnodes = []
    for l in lines[st+1:en]:
        m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
        if m: allnodes.append((len(m.group(1)) // 2, int(m.group(2)), dm(m.group(3))))
    agg, stack = {}, []
    for d, c, n in allnodes:
        stack = stack[:d] + [n]
        if sub in n:
            k = " < ".join(reversed(stack[max(0, d-4):d]))
            agg[k] = agg.get(k, 0) + c
    for k, v in sorted(agg.items(), key=lambda x: -x[1])[:8]:
        print(f"{v:6d} {k}")
