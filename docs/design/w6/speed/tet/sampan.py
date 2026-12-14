# usage: sampan.py <sample.txt> [pattern ...]
# Reads a macOS `sample` call graph. Prints, for each pattern, the share of busy samples whose stack
# contains a frame with that substring (inclusive), then the top self frames. Busy = not in a wait syscall.
import collections
import re
import sys

lines = open(sys.argv[1]).read().split("\n")
start = next(i for i, l in enumerate(lines) if l.startswith("Call graph:"))
end = next(i for i, l in enumerate(lines) if l.startswith("Total number in stack") or l.startswith("Sort by top of stack"))
nodes = []
for l in lines[start + 1 : end]:
    m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
    if not m:
        continue
    nodes.append((len(m.group(1)), int(m.group(2)), re.sub(r"\s+\(in .*$", "", m.group(3)).strip()))
idle = ("__psynch", "_pthread_cond", "semaphore", "kevent", "mach_msg", "__ulock", "psynch", "nanosleep", "swtch_pri", "__workq_kernreturn", "sched_yield", "thread_switch", "pthread_cond_wait", "park", "wait_until")
pats = sys.argv[2:]
inc = collections.Counter()
selfc = collections.Counter()
total = 0
st = []
for i, (d, c, n) in enumerate(nodes):
    while st and st[-1][0] >= d:
        st.pop()
    st.append((d, n))
    # self = c - sum of direct children
    ch = 0
    j = i + 1
    while j < len(nodes) and nodes[j][0] > d:
        if j == i + 1 or nodes[j][0] == nodes[i + 1][0]:
            ch += nodes[j][1] if nodes[j][0] == nodes[i + 1][0] else 0
        j += 1
    s = c - ch
    if s <= 0:
        continue
    names = [x[1] for x in st]
    if any(t in x for x in names[-4:] for t in idle):
        continue
    total += s
    selfc[names[-1]] += s
    for p in pats:
        if all(any(q in x for x in names) for q in p.split("&")):
            inc[p] += s
print("busy samples", total)
for p in pats:
    print(f"{inc[p]:8d} {100 * inc[p] / max(total, 1):5.1f}%  {p}")
print("top self:")
for n, c in selfc.most_common(30):
    print(f"{c:8d} {100 * c / max(total, 1):5.1f}%  {n[:120]}")
