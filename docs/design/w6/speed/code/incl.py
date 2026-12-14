import sys, re, collections
# usage: incl.py <sample.txt> [top=40] [filter-substring]
# Inclusive samples per function (a function counts once per stack path) and self samples, main thread only
# (the thread whose root is the main-thread dispatch queue). Names are Rust v0 mangled; a readable tail is printed.
f = sys.argv[1]; top = int(sys.argv[2]) if len(sys.argv) > 2 else 40; flt = sys.argv[3] if len(sys.argv) > 3 else ""
rx = re.compile(r'^([ +!:|]*?)(\d+) (\S+)')
inc = collections.Counter(); selfc = collections.Counter()
stack = []  # (col, name)
in_graph = False; thread = None; total = 0
nodes = []
for line in open(f, errors="replace"):
    if line.startswith("Call graph"): in_graph = True; continue
    if line.startswith("Total number in stack") or line.startswith("Sort by top"): break
    if not in_graph: continue
    m = rx.match(line)
    if not m: continue
    col = len(m.group(1)); n = int(m.group(2)); name = m.group(3)
    nodes.append((col, n, name))
# group by thread: top-level nodes have col == 4 ("    N Thread_")
cur = []
threads = []
for col, n, name in nodes:
    if name.startswith("Thread_"):
        cur = []; threads.append((n, name, cur)); continue
    cur.append((col, n, name))
# all threads: a worker that waits is not work; percentages are of the busy samples
idle = ("__psynch_cvwait", "__ulock_wait", "_pthread_cond_wait", "__semwait_signal", "mach_msg2_trap", "_kevent")
inc = collections.Counter(); selfc = collections.Counter(); busy = 0
for _, tname, seq in threads:
    st = []
    for i, (col, n, name) in enumerate(seq):
        while st and st[-1][0] >= col: st.pop()
        names = [s_[1] for s_ in st]
        if name not in names: inc[name] += n
        st.append((col, name, n))
        j = i + 1; mincol = None; s2 = 0
        while j < len(seq) and seq[j][0] > col:
            if mincol is None: mincol = seq[j][0]
            if seq[j][0] == mincol: s2 += seq[j][1]
            j += 1
        selfc[name] += n - s2
for k in list(selfc):
    if k in idle: continue
    busy += selfc[k]
tot = busy
def pretty(name):
    return re.sub(r'_?RNv|_RIN|_RNC|Cs[0-9A-Za-z]{10,12}_|NtB\d+_|\d+(?=[a-zA-Z])', lambda m: '' if not m.group(0).isdigit() else '', name)[:110]
print(f"busy samples (all threads, idle waits excluded) {tot}")
print("--- inclusive")
for name, n in inc.most_common(top*3):
    if flt in name: print(f"{n:7d} {100*n/tot:5.1f}%  {name[:150]}")
    if sum(1 for _ in [0]) and False: pass
print("--- self")
for name, n in selfc.most_common(top+8):
    if name in idle: continue
    print(f"{n:7d} {100*n/tot:5.1f}%  {name[:150]}")
