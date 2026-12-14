# usage: serial.py <sample.txt> <crate-substring> [depth]
# Busy samples whose stack contains <crate-substring> but no rayon_core frame ("serial" on a 1-thread run),
# grouped by the first <depth> (default 1) frames of that crate counted from the outermost.
import collections
import re
import sys

lines = open(sys.argv[1]).read().split("\n")
crate = sys.argv[2]
depth = int(sys.argv[3]) if len(sys.argv) > 3 else 1
start = next(i for i, l in enumerate(lines) if l.startswith("Call graph:"))
end = next(i for i, l in enumerate(lines) if l.startswith("Total number in stack"))
nodes = []
for l in lines[start + 1 : end]:
    m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
    if m:
        nodes.append((len(m.group(1)), int(m.group(2)), re.sub(r"\s+\(in .*$", "", m.group(3)).strip()))
idle = ("__psynch", "_pthread_cond", "semaphore", "kevent", "mach_msg", "__ulock", "psynch", "nanosleep", "swtch_pri", "__workq_kernreturn", "sched_yield", "thread_switch", "pthread_cond_wait", "park", "wait_until")
ser = collections.Counter()
par = 0
tot = 0
st = []
for i, (d, c, n) in enumerate(nodes):
    while st and st[-1][0] >= d:
        st.pop()
    st.append((d, n))
    ch = 0
    j = i + 1
    while j < len(nodes) and nodes[j][0] > d:
        if nodes[j][0] == nodes[i + 1][0]:
            ch += nodes[j][1]
        j += 1
    s = c - ch
    names = [x[1] for x in st]
    if s <= 0 or any(t in x for x in names[-4:] for t in idle) or not any(crate in x for x in names):
        continue
    tot += s
    if any("rayon_core" in x for x in names):
        par += s
        continue
    mine = [x for x in names if crate in x]
    ser[" > ".join(re.sub(r"^_R\w*?\d+(\w+?)$", r"\1", x)[-60:] for x in mine[:depth])] += s
print(f"{crate}: busy {tot}, under rayon {par}, serial {tot - par}")
for k, c in ser.most_common(14):
    print(f"{c:7d} {100 * c / tot:5.1f}%  {k}")
