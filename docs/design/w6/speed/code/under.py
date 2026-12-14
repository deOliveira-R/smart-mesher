import sys, re
# usage: under.py <sample.txt> <ancestor-substr> <target-substr>
# Samples of the topmost <target> frame that has an <ancestor> frame above it (all threads), and the total
# of busy samples, so a share can be quoted. Same sample parser as incl.py.
f, anc, tgt = sys.argv[1:4]
rx = re.compile(r'^([ +!:|]*?)(\d+) (\S+)')
idle = ("__psynch_cvwait", "__ulock_wait", "_pthread_cond_wait", "__semwait_signal", "mach_msg2_trap", "_kevent")
seqs = []; cur = None; graph = False
for line in open(f, errors="replace"):
    if line.startswith("Call graph"): graph = True; continue
    if line.startswith("Total number in stack") or line.startswith("Sort by top"): break
    if not graph: continue
    m = rx.match(line)
    if not m: continue
    col, n, name = len(m.group(1)), int(m.group(2)), m.group(3)
    if name.startswith("Thread_"): cur = []; seqs.append(cur); continue
    cur.append((col, n, name))
hit = 0; busy = 0
for seq in seqs:
    st = []
    for i, (col, n, name) in enumerate(seq):
        while st and st[-1][0] >= col: st.pop()
        if tgt in name and any(anc in s[1] for s in st) and not any(tgt in s[1] for s in st): hit += n
        st.append((col, name))
        j = i + 1; mc = None; s2 = 0
        while j < len(seq) and seq[j][0] > col:
            if mc is None: mc = seq[j][0]
            if seq[j][0] == mc: s2 += seq[j][1]
            j += 1
        if name not in idle: busy += n - s2
print(f"{tgt!r} under {anc!r}: {hit} of {busy} busy samples = {100*hit/busy:.1f}%")
